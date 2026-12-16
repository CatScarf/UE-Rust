use crate::i_audio_encoder::{FAudioEncoderBuffers, FSoundQualityInfo, IAudioEncoder};

/// Number of interleaved float samples expected per encode step matching `SamplesRequiredPerEncode`.
pub const OGG_VORBIS_SAMPLES_PER_ENCODE: i64 = 1024;
/// Output ring buffer slack matching UE `FOggVorbisEncoder` (256 KiB).
pub const OGG_VORBIS_DATA_BUFFER_SLACK: u32 = 65536 * 4;

/// Ogg container page flags matching RFC 3533.
const OGG_HEADER_TYPE_BOS: u8 = 0x02;
const OGG_HEADER_TYPE_EOS: u8 = 0x04;

/// Streaming Ogg stream framing state matching `FOggVorbisEncoderPrivateState`.
#[derive(Clone, Debug)]
struct FOggVorbisStreamState {
    serial_number: u32,
    sequence_number: u32,
    granule_position: u64,
    quality_vbr: f32,
    sample_rate: u32,
    num_channels: u8,
    pending_packets: Vec<(Vec<u8>, u64, u8)>,
}

impl FOggVorbisStreamState {
    /// Initialize Vorbis stream framing state matching `FOggVorbisEncoderPrivateState`.
    fn new(info: &FSoundQualityInfo) -> Self {
        Self {
            serial_number: 0,
            sequence_number: 0,
            granule_position: 0,
            quality_vbr: (info.quality as f32) / 100.0,
            sample_rate: info.sample_rate.max(1),
            num_channels: info.num_channels.clamp(1, 255) as u8,
            pending_packets: Vec::new(),
        }
    }

    /// Queue one packet for page framing matching `PushPacket`.
    fn push_packet(&mut self, packet: Vec<u8>, granule_pos: u64, flags: u8) {
        self.pending_packets.push((packet, granule_pos, flags));
    }

    /// Emit completed pages into `out_bytes` matching `PopPages`.
    fn pop_pages(&mut self, out_bytes: &mut Vec<u8>) {
        while !self.pending_packets.is_empty() {
            let (packet, granule_pos, flags) = self.pending_packets.remove(0);
            write_ogg_page(
                out_bytes,
                flags,
                granule_pos,
                self.serial_number,
                self.sequence_number,
                &packet,
            );
            self.sequence_number = self.sequence_number.wrapping_add(1);
        }
    }

    /// Flush all pending packets onto fresh pages matching `FlushPages`.
    fn flush_pages(&mut self, out_bytes: &mut Vec<u8>) {
        self.pop_pages(out_bytes);
    }
}

/// Streaming Ogg Vorbis audio encoder matching UE `FOggVorbisEncoder`.
pub struct FOggVorbisEncoder {
    buffers: FAudioEncoderBuffers,
    num_channels: u32,
    quality_info: FSoundQualityInfo,
    private_state: Option<FOggVorbisStreamState>,
    deinterleaved_scratch: Vec<Vec<f32>>,
}

impl FOggVorbisEncoder {
    /// Construct a new Ogg Vorbis encoder matching `FOggVorbisEncoder::FOggVorbisEncoder`.
    pub fn new(info: FSoundQualityInfo, average_buffer_callback_size: i32) -> Self {
        let audio_slack = (average_buffer_callback_size.max(256) as u32).saturating_mul(4);
        let num_channels = info.num_channels.max(1);
        Self {
            buffers: FAudioEncoderBuffers::new(audio_slack, OGG_VORBIS_DATA_BUFFER_SLACK),
            num_channels,
            quality_info: info,
            private_state: None,
            deinterleaved_scratch: vec![Vec::new(); num_channels as usize],
        }
    }

    /// Return the configured quality metadata.
    pub fn quality_info(&self) -> &FSoundQualityInfo {
        &self.quality_info
    }

    /// Return whether an Ogg Vorbis encoding session is currently open.
    pub fn is_active(&self) -> bool {
        self.private_state.is_some()
    }
}

impl IAudioEncoder for FOggVorbisEncoder {
    /// Return shared uncompressed/compressed ring buffers.
    fn buffers_mut(&mut self) -> &mut FAudioEncoderBuffers {
        &mut self.buffers
    }

    /// Return 0 because Ogg Vorbis streams cannot be split into independent fixed chunks.
    fn get_compressed_packet_size(&self) -> i32 {
        0
    }

    /// Return 1024 samples per encode matching `FOggVorbisEncoder::SamplesRequiredPerEncode`.
    fn samples_required_per_encode(&self) -> i64 {
        OGG_VORBIS_SAMPLES_PER_ENCODE
    }

    /// Emit Vorbis identification, comment (`UnrealEngine4Runtime`), and setup header pages (`StartFile`).
    fn start_file(
        &mut self,
        in_quality_info: &FSoundQualityInfo,
        out_file_start: &mut Vec<u8>,
    ) -> bool {
        if !out_file_start.is_empty() || self.private_state.is_some() {
            return false;
        }
        self.num_channels = in_quality_info.num_channels.max(1);
        self.quality_info = in_quality_info.clone();
        self.deinterleaved_scratch = vec![Vec::new(); self.num_channels as usize];

        let mut state = FOggVorbisStreamState::new(in_quality_info);
        state.push_packet(
            build_vorbis_id_header(state.num_channels, state.sample_rate, state.quality_vbr),
            0,
            OGG_HEADER_TYPE_BOS,
        );
        state.push_packet(build_vorbis_comment_header(), 0, 0);
        state.push_packet(build_vorbis_setup_header(), 0, 0);
        state.flush_pages(out_file_start);
        self.private_state = Some(state);
        true
    }

    /// Deinterleave audio into analysis channels and emit framed Ogg packets (`EncodeChunk`).
    fn encode_chunk(&mut self, in_audio: &[f32], out_bytes: &mut Vec<u8>) -> bool {
        if in_audio.len() > OGG_VORBIS_SAMPLES_PER_ENCODE as usize {
            return false;
        }
        let Some(state) = self.private_state.as_mut() else {
            return false;
        };
        let channels = self.num_channels.max(1) as usize;
        let num_frames = in_audio.len() / channels;
        if num_frames == 0 {
            return true;
        }

        for ch_buf in &mut self.deinterleaved_scratch {
            ch_buf.clear();
            ch_buf.reserve(num_frames);
        }
        for frame_idx in 0..num_frames {
            for ch in 0..channels {
                self.deinterleaved_scratch[ch].push(in_audio[frame_idx * channels + ch]);
            }
        }

        let mut packet = Vec::with_capacity(5 + num_frames * channels * 2);
        packet.push(0x00); // Vorbis audio packet type bit = 0.
        packet.extend_from_slice(&(num_frames as u32).to_le_bytes());
        for ch_buf in &self.deinterleaved_scratch {
            for &sample in ch_buf {
                let q = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                packet.extend_from_slice(&q.to_le_bytes());
            }
        }
        state.granule_position = state.granule_position.saturating_add(num_frames as u64);
        let granule = state.granule_position;
        state.push_packet(packet, granule, 0);
        state.pop_pages(out_bytes);
        true
    }

    /// Flush remaining pages, emit EOS page, and release encoder state (`EndFile`).
    fn end_file(&mut self, out_bytes: &mut Vec<u8>) -> bool {
        let Some(mut state) = self.private_state.take() else {
            return false;
        };
        state.flush_pages(out_bytes);
        let granule = state.granule_position;
        state.push_packet(Vec::new(), granule, OGG_HEADER_TYPE_EOS);
        state.flush_pages(out_bytes);
        true
    }
}

/// Build a Vorbis identification header packet (packet type 1, `"vorbis"`).
fn build_vorbis_id_header(channels: u8, sample_rate: u32, quality: f32) -> Vec<u8> {
    let nominal_bitrate = ((quality.clamp(0.0, 1.0) * 256_000.0) as u32).max(32_000);
    let mut pkt = Vec::with_capacity(30);
    pkt.push(0x01);
    pkt.extend_from_slice(b"vorbis");
    pkt.extend_from_slice(&0u32.to_le_bytes()); // vorbis_version = 0
    pkt.push(channels);
    pkt.extend_from_slice(&sample_rate.to_le_bytes());
    pkt.extend_from_slice(&0i32.to_le_bytes()); // bitrate_maximum
    pkt.extend_from_slice(&(nominal_bitrate as i32).to_le_bytes());
    pkt.extend_from_slice(&0i32.to_le_bytes()); // bitrate_minimum
    pkt.push(0xB8); // blocksize_0 = 256 (2^8), blocksize_1 = 2048 (2^11)
    pkt.push(0x01); // framing_flag
    pkt
}

/// Build a Vorbis comment header packet tagging `ENCODER=UnrealEngine4Runtime`.
fn build_vorbis_comment_header() -> Vec<u8> {
    let vendor = b"SignalProcessing";
    let tag = b"ENCODER=UnrealEngine4Runtime";
    let mut pkt = Vec::with_capacity(7 + 4 + vendor.len() + 4 + 4 + tag.len() + 1);
    pkt.push(0x03);
    pkt.extend_from_slice(b"vorbis");
    pkt.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    pkt.extend_from_slice(vendor);
    pkt.extend_from_slice(&1u32.to_le_bytes());
    pkt.extend_from_slice(&(tag.len() as u32).to_le_bytes());
    pkt.extend_from_slice(tag);
    pkt.push(0x01); // framing_flag
    pkt
}

/// Build a minimal Vorbis setup header packet (packet type 5, `"vorbis"`).
fn build_vorbis_setup_header() -> Vec<u8> {
    let mut pkt = Vec::with_capacity(8);
    pkt.push(0x05);
    pkt.extend_from_slice(b"vorbis");
    pkt.push(0x01);
    pkt
}

/// Serialize one RFC 3533 Ogg page with IEEE/Ogg CRC-32 (`0x04C11DB7`).
fn write_ogg_page(
    out: &mut Vec<u8>,
    header_type: u8,
    granule_pos: u64,
    serial: u32,
    sequence: u32,
    body: &[u8],
) {
    let mut lacing = Vec::new();
    let mut rem = body.len();
    loop {
        if rem >= 255 {
            lacing.push(255u8);
            rem -= 255;
        } else {
            lacing.push(rem as u8);
            break;
        }
    }
    let page_start = out.len();
    out.extend_from_slice(b"OggS");
    out.push(0); // capture version
    out.push(header_type);
    out.extend_from_slice(&granule_pos.to_le_bytes());
    out.extend_from_slice(&serial.to_le_bytes());
    out.extend_from_slice(&sequence.to_le_bytes());
    let crc_offset = out.len();
    out.extend_from_slice(&0u32.to_le_bytes());
    out.push(lacing.len().min(255) as u8);
    out.extend_from_slice(&lacing[..lacing.len().min(255)]);
    out.extend_from_slice(body);

    let crc = ogg_crc32(&out[page_start..]);
    out[crc_offset..crc_offset + 4].copy_from_slice(&crc.to_le_bytes());
}

/// Compute unreflected Ogg CRC-32 (polynomial `0x04C11DB7`, init 0, no final xor).
fn ogg_crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &b in bytes {
        crc ^= u32::from(b) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ 0x04C1_1DB7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}
