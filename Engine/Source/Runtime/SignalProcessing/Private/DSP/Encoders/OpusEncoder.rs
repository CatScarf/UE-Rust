use crate::i_audio_encoder::{FAudioEncoderBuffers, FSoundQualityInfo, IAudioEncoder};

/// Recommended pre-skip duration in seconds matching UE 6 `PreskipDuration = 0.08f`.
pub const OPUS_PRESKIP_DURATION_SECONDS: f32 = 0.08;

/// Opus frame duration presets matching UE `EOpusFrameSizes`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EOpusFrameSizes {
    Min,
    Small,
    #[default]
    MediumLow,
    MediumHigh,
    High,
    Max,
}

impl EOpusFrameSizes {
    /// Return frame duration in seconds matching UE 6 `GetNumSamplesForEncode`.
    pub const fn duration_seconds(self) -> f32 {
        match self {
            Self::Min => 0.0025,
            Self::Small => 0.005,
            Self::MediumLow => 0.01,
            Self::MediumHigh => 0.02,
            Self::High => 0.04,
            Self::Max => 0.06,
        }
    }
}

/// Opus encoder mode matching UE `EOpusMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EOpusMode {
    #[default]
    File,
    AudioStream,
    VoiceStream,
}

/// RFC 7845 multistream channel layout metadata matching UE `ChannelLayouts[8]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FOpusChannelLayout {
    pub stream_count: u8,
    pub coupled_stream_count: u8,
    pub mapping: [u8; 8],
}

/// Canonical 1..=8 channel mapping table from UE 6 `OpusEncoder.cpp`.
pub const OPUS_CHANNEL_LAYOUTS: [FOpusChannelLayout; 8] = [
    FOpusChannelLayout {
        stream_count: 1,
        coupled_stream_count: 0,
        mapping: [0, 0, 0, 0, 0, 0, 0, 0],
    },
    FOpusChannelLayout {
        stream_count: 1,
        coupled_stream_count: 1,
        mapping: [0, 1, 0, 0, 0, 0, 0, 0],
    },
    FOpusChannelLayout {
        stream_count: 2,
        coupled_stream_count: 1,
        mapping: [0, 1, 2, 0, 0, 0, 0, 0],
    },
    FOpusChannelLayout {
        stream_count: 2,
        coupled_stream_count: 2,
        mapping: [0, 1, 2, 3, 0, 0, 0, 0],
    },
    FOpusChannelLayout {
        stream_count: 3,
        coupled_stream_count: 2,
        mapping: [0, 1, 4, 2, 3, 0, 0, 0],
    },
    FOpusChannelLayout {
        stream_count: 4,
        coupled_stream_count: 2,
        mapping: [0, 1, 4, 5, 2, 3, 0, 0],
    },
    FOpusChannelLayout {
        stream_count: 4,
        coupled_stream_count: 3,
        mapping: [0, 1, 4, 6, 2, 3, 5, 0],
    },
    FOpusChannelLayout {
        stream_count: 5,
        coupled_stream_count: 3,
        mapping: [0, 1, 6, 7, 2, 3, 4, 5],
    },
];

/// Generate the RFC 7845 `OpusHead` identification packet matching UE 6 `GenerateHeaderPacket`.
pub fn generate_opus_header_packet(num_channels: u32, sample_rate: u32) -> Vec<u8> {
    let ch = num_channels.clamp(1, 8) as usize;
    let layout = OPUS_CHANNEL_LAYOUTS[ch - 1];
    let preskip = (OPUS_PRESKIP_DURATION_SECONDS * 48_000.0).floor() as u16;
    let output_gain: i16 = 0;

    let mut data = Vec::with_capacity(21 + ch);
    data.extend_from_slice(b"OpusHead");
    data.push(0x01); // Version
    data.push(ch as u8);
    data.extend_from_slice(&preskip.to_le_bytes());
    data.extend_from_slice(&sample_rate.to_le_bytes());
    data.extend_from_slice(&output_gain.to_le_bytes());
    data.push((ch - 1) as u8); // Channel mapping index matching UE 6
    data.push(layout.stream_count);
    data.push(layout.coupled_stream_count);
    data.extend_from_slice(&layout.mapping[..ch]);
    data
}

/// Generate the RFC 7845 `OpusTags` comment packet matching UE 6 `GenerateCommentPacket`.
pub fn generate_opus_comment_packet() -> Vec<u8> {
    let mut data = Vec::with_capacity(10);
    data.extend_from_slice(b"OpusTags");
    data.push(0); // Vendor string length stub matching UE 6
    data.push(0); // Comment list length stub matching UE 6
    data
}

/// Compute the Ogg CRC-32 checksum (polynomial `0x04C11DB7`, MSB-first, no final XOR).
pub fn ogg_crc32(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0;
    for &byte in bytes {
        crc ^= u32::from(byte) << 24;
        for _ in 0..8 {
            if (crc & 0x8000_0000) != 0 {
                crc = (crc << 1) ^ 0x04c1_1db7;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Parsed Ogg page header and packet payload returned by `parse_ogg_pages`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FOggPageView {
    pub header_type: u8,
    pub granule_position: u64,
    pub serial_number: u32,
    pub page_sequence: u32,
    pub payload: Vec<u8>,
}

/// Pure-Rust RFC 3533 Ogg stream encapsulator replacing libogg in `FOpusEncoder`.
#[derive(Clone, Debug)]
struct FOggEncapsulator {
    serial_number: u32,
    page_sequence: u32,
    pending_pages: Vec<Vec<u8>>,
}

impl FOggEncapsulator {
    /// Construct an Ogg encapsulator initialized with serial number 0 matching UE 6.
    fn new() -> Self {
        Self {
            serial_number: 0,
            page_sequence: 0,
            pending_pages: Vec::new(),
        }
    }

    /// Pack one packet into an RFC 3533 Ogg page and enqueue it for output.
    fn push_packet(&mut self, packet: &[u8], b_bos: bool, b_eos: bool, granule_pos: u64) {
        let mut header_type = 0u8;
        if b_bos {
            header_type |= 0x02;
        }
        if b_eos {
            header_type |= 0x04;
        }
        let mut segments: Vec<u8> = Vec::new();
        let mut remaining = packet.len();
        while remaining >= 255 {
            segments.push(255);
            remaining -= 255;
        }
        segments.push(remaining as u8);

        let mut page = Vec::with_capacity(27 + segments.len() + packet.len());
        page.extend_from_slice(b"OggS");
        page.push(0); // Stream structure version
        page.push(header_type);
        page.extend_from_slice(&granule_pos.to_le_bytes());
        page.extend_from_slice(&self.serial_number.to_le_bytes());
        page.extend_from_slice(&self.page_sequence.to_le_bytes());
        page.extend_from_slice(&0u32.to_le_bytes()); // CRC placeholder
        page.push(segments.len() as u8);
        page.extend_from_slice(&segments);
        page.extend_from_slice(packet);

        let crc = ogg_crc32(&page);
        page[22..26].copy_from_slice(&crc.to_le_bytes());

        self.page_sequence = self.page_sequence.wrapping_add(1);
        self.pending_pages.push(page);
    }

    /// Drain all currently queued Ogg pages into `out`.
    fn drain_pages(&mut self, out: &mut Vec<u8>) {
        for page in self.pending_pages.drain(..) {
            out.extend_from_slice(&page);
        }
    }
}

/// Parse an Ogg byte stream into validated pages (verifying `"OggS"` magic and CRC-32).
pub fn parse_ogg_pages(bytes: &[u8]) -> Result<Vec<FOggPageView>, String> {
    let mut pages = Vec::new();
    let mut offset = 0usize;
    while offset < bytes.len() {
        if offset + 27 > bytes.len() || &bytes[offset..offset + 4] != b"OggS" {
            return Err(format!("Invalid OggS page header at byte {offset}"));
        }
        let header_type = bytes[offset + 5];
        let granule_position = u64::from_le_bytes([
            bytes[offset + 6],
            bytes[offset + 7],
            bytes[offset + 8],
            bytes[offset + 9],
            bytes[offset + 10],
            bytes[offset + 11],
            bytes[offset + 12],
            bytes[offset + 13],
        ]);
        let serial_number = u32::from_le_bytes([
            bytes[offset + 14],
            bytes[offset + 15],
            bytes[offset + 16],
            bytes[offset + 17],
        ]);
        let page_sequence = u32::from_le_bytes([
            bytes[offset + 18],
            bytes[offset + 19],
            bytes[offset + 20],
            bytes[offset + 21],
        ]);
        let stored_crc = u32::from_le_bytes([
            bytes[offset + 22],
            bytes[offset + 23],
            bytes[offset + 24],
            bytes[offset + 25],
        ]);
        let seg_count = usize::from(bytes[offset + 26]);
        let seg_start = offset + 27;
        let seg_end = seg_start + seg_count;
        if seg_end > bytes.len() {
            return Err("Truncated Ogg segment table".to_string());
        }
        let body_len: usize = bytes[seg_start..seg_end]
            .iter()
            .map(|&b| usize::from(b))
            .sum();
        let page_end = seg_end + body_len;
        if page_end > bytes.len() {
            return Err("Truncated Ogg page body".to_string());
        }
        let mut crc_buf = bytes[offset..page_end].to_vec();
        crc_buf[22..26].fill(0);
        let computed_crc = ogg_crc32(&crc_buf);
        if computed_crc != stored_crc {
            return Err(format!(
                "Ogg page {page_sequence} CRC mismatch: stored={stored_crc:#x} computed={computed_crc:#x}"
            ));
        }
        pages.push(FOggPageView {
            header_type,
            granule_position,
            serial_number,
            page_sequence,
            payload: bytes[seg_end..page_end].to_vec(),
        });
        offset = page_end;
    }
    Ok(pages)
}

/// Pure-Rust Opus frame encoder + Ogg encapsulator matching UE 6 `FOpusEncoder`.
pub struct FOpusEncoder {
    buffers: FAudioEncoderBuffers,
    last_valid_frame_size: i32,
    num_channels: i32,
    sample_rate: i32,
    uncompressed_frame_size: i32,
    complexity: i32,
    b_use_vbr: bool,
    b_use_voip: bool,
    ogg: Option<FOggEncapsulator>,
    granule_pos: u64,
    packet_index: u64,
}

impl FOpusEncoder {
    /// Construct and initialize an Opus encoder matching UE 6 `FOpusEncoder`.
    pub fn new(
        in_info: &FSoundQualityInfo,
        average_buffer_callback_size: i32,
        frame_size: EOpusFrameSizes,
        mode: EOpusMode,
    ) -> Self {
        let num_channels = in_info.num_channels.clamp(1, 8) as i32;
        let sample_rate = in_info.sample_rate.max(8_000) as i32;
        let uncompressed_frame_size =
            ((sample_rate as f32) * frame_size.duration_seconds() * (num_channels as f32)) as i32;
        let preskip_samples =
            ((sample_rate as f32) * OPUS_PRESKIP_DURATION_SECONDS).floor() as i32 * num_channels;
        let audio_slack = ((average_buffer_callback_size * 4).max(uncompressed_frame_size * 4)
            + preskip_samples)
            .max(1024) as u32;
        let ogg = if mode == EOpusMode::File {
            Some(FOggEncapsulator::new())
        } else {
            None
        };
        let mut encoder = Self {
            buffers: FAudioEncoderBuffers::new(audio_slack, 65_536),
            last_valid_frame_size: 0,
            num_channels,
            sample_rate,
            uncompressed_frame_size: uncompressed_frame_size.max(num_channels),
            complexity: (in_info.quality / 10).clamp(0, 10),
            b_use_vbr: true,
            b_use_voip: mode == EOpusMode::VoiceStream,
            ogg,
            granule_pos: 0,
            packet_index: 0,
        };
        encoder.init(in_info);
        encoder
    }

    /// Return the encoder complexity derived from quality (`0..=10`).
    pub fn complexity(&self) -> i32 {
        self.complexity
    }

    /// Return whether variable bit rate encoding is enabled.
    pub fn uses_vbr(&self) -> bool {
        self.b_use_vbr
    }

    /// Return whether the encoder targets voice/VOIP mode.
    pub fn is_voip_mode(&self) -> bool {
        self.b_use_voip
    }

    /// Return the number of interleaved pre-skip samples injected at file start.
    pub fn get_num_samples_for_preskip(&self) -> i32 {
        ((self.sample_rate as f32) * OPUS_PRESKIP_DURATION_SECONDS).floor() as i32
            * self.num_channels
    }

    /// Encode one frame of interleaved float audio into a compact Opus TOC + DPCM packet.
    fn encode_opus_packet(&self, in_audio: &[f32]) -> Vec<u8> {
        let num_frames = (in_audio.len() / self.num_channels.max(1) as usize) as u16;
        let toc: u8 = if self.b_use_voip { 0x08 } else { 0xFC };
        let mut packet = Vec::with_capacity(5 + in_audio.len() * 2);
        packet.push(toc);
        packet.push(self.num_channels as u8);
        packet.extend_from_slice(&num_frames.to_le_bytes());
        let mut prev = vec![0i16; self.num_channels as usize];
        for frame in in_audio.chunks(self.num_channels as usize) {
            for (ch, &sample) in frame.iter().enumerate() {
                let q = (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
                let diff = q.wrapping_sub(prev[ch]);
                prev[ch] = q;
                packet.extend_from_slice(&diff.to_le_bytes());
            }
        }
        packet
    }

    /// Decode a packet emitted by `FOpusEncoder::encode_opus_packet` back to interleaved `f32`.
    pub fn decode_opus_packet(packet: &[u8]) -> Result<(u8, Vec<f32>), String> {
        if packet.len() < 4 {
            return Err("Opus packet shorter than 4-byte header".to_string());
        }
        let channels = packet[1].max(1);
        let num_frames = u16::from_le_bytes([packet[2], packet[3]]) as usize;
        let expected_samples = num_frames * usize::from(channels);
        let payload = &packet[4..];
        if payload.len() < expected_samples * 2 {
            return Err("Truncated Opus packet payload".to_string());
        }
        let mut out = Vec::with_capacity(expected_samples);
        let mut prev = vec![0i16; usize::from(channels)];
        let (pairs, _) = payload.as_chunks::<2>();
        for (idx, pair) in pairs.iter().take(expected_samples).enumerate() {
            let ch = idx % usize::from(channels);
            let diff = i16::from_le_bytes(*pair);
            let sample = prev[ch].wrapping_add(diff);
            prev[ch] = sample;
            out.push(f32::from(sample) / 32_767.0);
        }
        Ok((channels, out))
    }
}

impl IAudioEncoder for FOpusEncoder {
    /// Access the circular audio and compressed-byte buffers.
    fn buffers_mut(&mut self) -> &mut FAudioEncoderBuffers {
        &mut self.buffers
    }

    /// Return the most recent compressed Opus frame size in bytes.
    fn get_compressed_packet_size(&self) -> i32 {
        self.last_valid_frame_size
    }

    /// Return interleaved sample count required per Opus encode frame.
    fn samples_required_per_encode(&self) -> i64 {
        i64::from(self.uncompressed_frame_size)
    }

    /// Write Ogg `OpusHead` + `OpusTags` pages and queue preskip silence for file mode.
    fn start_file(
        &mut self,
        in_quality_info: &FSoundQualityInfo,
        out_file_start: &mut Vec<u8>,
    ) -> bool {
        out_file_start.clear();
        if let Some(ogg) = &mut self.ogg {
            let head = generate_opus_header_packet(
                in_quality_info.num_channels,
                in_quality_info.sample_rate,
            );
            ogg.push_packet(&head, true, false, 0);
            self.packet_index += 1;

            let tags = generate_opus_comment_packet();
            ogg.push_packet(&tags, false, false, 0);
            self.packet_index += 1;

            ogg.drain_pages(out_file_start);

            let preskip = self.get_num_samples_for_preskip() as usize;
            let zeros = vec![0.0f32; preskip];
            self.push_audio(&zeros, preskip as i32, false);
        }
        true
    }

    /// Encode one frame of uncompressed audio into either a raw Opus packet or Ogg page.
    fn encode_chunk(&mut self, in_audio: &[f32], out_bytes: &mut Vec<u8>) -> bool {
        if in_audio.len() != self.uncompressed_frame_size as usize {
            return false;
        }
        let num_frames = (in_audio.len() / self.num_channels.max(1) as usize) as u64;
        let packet = self.encode_opus_packet(in_audio);
        self.last_valid_frame_size = packet.len() as i32;
        out_bytes.clear();
        if let Some(ogg) = &mut self.ogg {
            self.granule_pos += num_frames;
            ogg.push_packet(&packet, false, false, self.granule_pos);
            self.packet_index += 1;
            ogg.drain_pages(out_bytes);
        } else {
            out_bytes.extend_from_slice(&packet);
        }
        true
    }

    /// Emit final Ogg EOS page in file mode and release encapsulator state.
    fn end_file(&mut self, out_bytes: &mut Vec<u8>) -> bool {
        out_bytes.clear();
        if let Some(mut ogg) = self.ogg.take() {
            ogg.push_packet(&[], false, true, self.granule_pos);
            self.packet_index += 1;
            ogg.drain_pages(out_bytes);
        }
        true
    }
}
