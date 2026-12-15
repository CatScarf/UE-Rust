use crate::audio_channel_utils::EAudioMixerChannel;

const SPEAKER_FRONT_LEFT: u32 = 0x1;
const SPEAKER_FRONT_RIGHT: u32 = 0x2;
const SPEAKER_FRONT_CENTER: u32 = 0x4;
const SPEAKER_LOW_FREQUENCY: u32 = 0x8;
const SPEAKER_BACK_LEFT: u32 = 0x10;
const SPEAKER_BACK_RIGHT: u32 = 0x20;
const SPEAKER_FRONT_LEFT_OF_CENTER: u32 = 0x40;
const SPEAKER_FRONT_RIGHT_OF_CENTER: u32 = 0x80;
const SPEAKER_BACK_CENTER: u32 = 0x100;
const SPEAKER_SIDE_LEFT: u32 = 0x200;
const SPEAKER_SIDE_RIGHT: u32 = 0x400;
const SPEAKER_TOP_CENTER: u32 = 0x800;
const SPEAKER_TOP_FRONT_LEFT: u32 = 0x1000;
const SPEAKER_TOP_FRONT_CENTER: u32 = 0x2000;
const SPEAKER_TOP_FRONT_RIGHT: u32 = 0x4000;
const SPEAKER_TOP_BACK_LEFT: u32 = 0x8000;
const SPEAKER_TOP_BACK_CENTER: u32 = 0x10000;
const SPEAKER_TOP_BACK_RIGHT: u32 = 0x20000;

const COMMON_MONO: u32 = SPEAKER_FRONT_CENTER;
const COMMON_STEREO: u32 = SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT;
const COMMON_STEREO_2_1: u32 = COMMON_STEREO | SPEAKER_LOW_FREQUENCY;
const COMMON_QUAD_BACK: u32 = COMMON_STEREO | SPEAKER_BACK_LEFT | SPEAKER_BACK_RIGHT;
const COMMON_QUAD_SIDE: u32 = COMMON_STEREO | SPEAKER_SIDE_LEFT | SPEAKER_SIDE_RIGHT;
const COMMON_SURROUND_3_0: u32 = COMMON_STEREO | SPEAKER_FRONT_CENTER;
const COMMON_SURROUND_3_1: u32 = COMMON_SURROUND_3_0 | SPEAKER_LOW_FREQUENCY;
const COMMON_SURROUND_4_0: u32 = COMMON_SURROUND_3_0 | SPEAKER_BACK_CENTER;
const COMMON_SURROUND_5_0: u32 = COMMON_SURROUND_3_0 | SPEAKER_BACK_LEFT | SPEAKER_BACK_RIGHT;
const COMMON_SURROUND_5_0_SIDE: u32 = COMMON_SURROUND_3_0 | SPEAKER_SIDE_LEFT | SPEAKER_SIDE_RIGHT;
const COMMON_SURROUND_5_1: u32 = COMMON_SURROUND_5_0 | SPEAKER_LOW_FREQUENCY;
const COMMON_SURROUND_5_1_SIDE: u32 = COMMON_SURROUND_5_0_SIDE | SPEAKER_LOW_FREQUENCY;
const COMMON_SURROUND_6_0: u32 = COMMON_SURROUND_5_0 | SPEAKER_BACK_CENTER;
const COMMON_SURROUND_6_1: u32 = COMMON_SURROUND_6_0 | SPEAKER_LOW_FREQUENCY;
const COMMON_SURROUND_7_0: u32 = COMMON_SURROUND_5_0 | SPEAKER_SIDE_LEFT | SPEAKER_SIDE_RIGHT;
const COMMON_SURROUND_7_1: u32 = COMMON_SURROUND_7_0 | SPEAKER_LOW_FREQUENCY;
const COMMON_SURROUND_7_1_SIDE: u32 =
    COMMON_SURROUND_7_1 | SPEAKER_FRONT_LEFT_OF_CENTER | SPEAKER_FRONT_RIGHT_OF_CENTER;
const COMMON_SURROUND_5_0_2: u32 =
    COMMON_SURROUND_5_0_SIDE | SPEAKER_TOP_FRONT_LEFT | SPEAKER_TOP_FRONT_RIGHT;
const COMMON_SURROUND_5_1_2: u32 =
    COMMON_SURROUND_5_1_SIDE | SPEAKER_TOP_FRONT_LEFT | SPEAKER_TOP_FRONT_RIGHT;
const COMMON_SURROUND_5_0_4: u32 = COMMON_SURROUND_5_0_SIDE
    | SPEAKER_TOP_FRONT_LEFT
    | SPEAKER_TOP_FRONT_RIGHT
    | SPEAKER_TOP_BACK_LEFT
    | SPEAKER_TOP_BACK_RIGHT;
const COMMON_SURROUND_5_1_4: u32 = COMMON_SURROUND_5_1_SIDE
    | SPEAKER_TOP_FRONT_LEFT
    | SPEAKER_TOP_FRONT_RIGHT
    | SPEAKER_TOP_BACK_LEFT
    | SPEAKER_TOP_BACK_RIGHT;
const COMMON_SURROUND_7_0_4: u32 = COMMON_SURROUND_7_0
    | SPEAKER_TOP_FRONT_LEFT
    | SPEAKER_TOP_FRONT_RIGHT
    | SPEAKER_TOP_BACK_LEFT
    | SPEAKER_TOP_BACK_RIGHT;
const COMMON_SURROUND_7_1_2: u32 =
    COMMON_SURROUND_7_1 | SPEAKER_TOP_FRONT_LEFT | SPEAKER_TOP_FRONT_RIGHT;
const COMMON_SURROUND_7_1_4: u32 = COMMON_SURROUND_7_1
    | SPEAKER_TOP_FRONT_LEFT
    | SPEAKER_TOP_FRONT_RIGHT
    | SPEAKER_TOP_BACK_LEFT
    | SPEAKER_TOP_BACK_RIGHT;
const COMMON_SURROUND_7_1_6: u32 = COMMON_SURROUND_7_1
    | SPEAKER_TOP_FRONT_LEFT
    | SPEAKER_TOP_FRONT_RIGHT
    | SPEAKER_TOP_CENTER
    | SPEAKER_TOP_BACK_LEFT
    | SPEAKER_TOP_BACK_RIGHT
    | SPEAKER_TOP_BACK_CENTER;

const COMMON_FORMATS: [(u32, &str); 24] = [
    (COMMON_MONO, "Mono"),
    (COMMON_STEREO, "Stereo"),
    (COMMON_STEREO_2_1, "Stereo 2.1"),
    (COMMON_SURROUND_3_0, "Surround 3.0 (LCR)"),
    (COMMON_SURROUND_3_1, "Surround 3.1 (LCR + LFE)"),
    (COMMON_SURROUND_4_0, "Surround 4.0"),
    (COMMON_QUAD_BACK, "Quad Back"),
    (COMMON_QUAD_SIDE, "Quad 4.0 (sides)"),
    (COMMON_SURROUND_5_0, "Surround 5.0"),
    (COMMON_SURROUND_5_1, "Surround 5.1"),
    (COMMON_SURROUND_5_1_SIDE, "Surround 5.1 (sides)"),
    (COMMON_SURROUND_6_0, "Surround 6.0"),
    (COMMON_SURROUND_6_1, "Surround 6.1"),
    (COMMON_SURROUND_7_0, "Surround 7.0"),
    (COMMON_SURROUND_7_1, "Surround 7.1"),
    (COMMON_SURROUND_5_0_2, "Surround 5.0.2"),
    (COMMON_SURROUND_5_0_4, "Surround 5.0.4"),
    (COMMON_SURROUND_5_1_2, "Surround 5.1.2"),
    (COMMON_SURROUND_5_1_4, "Surround 5.1.4"),
    (COMMON_SURROUND_7_0_4, "Surround 7.0.4"),
    (COMMON_SURROUND_7_1_2, "Surround 7.1.2"),
    (COMMON_SURROUND_7_1_4, "Surround 7.1.4"),
    (COMMON_SURROUND_7_1_SIDE, "Surround 7.1.4) (sides)"),
    (COMMON_SURROUND_7_1_6, "Surround (7.1.6)"),
];

/// Deprecated legacy speaker ordering enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EAudioSpeakers {
    #[default]
    FrontLeft,
    FrontRight,
    FrontCenter,
    LowFrequency,
    LeftSurround,
    RightSurround,
    LeftBack,
    RightBack,
    Count,
}

/// Return the debug name for a single WAV speaker bit.
pub fn lex_to_string_wav_channel_mask(in_single_speaker_mask: u32) -> &'static str {
    assert_eq!(
        in_single_speaker_mask.count_ones(),
        1,
        "Speaker mask must contain exactly one bit"
    );
    match in_single_speaker_mask {
        SPEAKER_FRONT_LEFT => "UE_SPEAKER_FRONT_LEFT",
        SPEAKER_FRONT_RIGHT => "UE_SPEAKER_FRONT_RIGHT",
        SPEAKER_FRONT_CENTER => "UE_SPEAKER_FRONT_CENTER",
        SPEAKER_LOW_FREQUENCY => "UE_SPEAKER_LOW_FREQUENCY",
        SPEAKER_BACK_LEFT => "UE_SPEAKER_BACK_LEFT",
        SPEAKER_BACK_RIGHT => "UE_SPEAKER_BACK_RIGHT",
        SPEAKER_FRONT_LEFT_OF_CENTER => "UE_SPEAKER_FRONT_LEFT_OF_CENTER",
        SPEAKER_FRONT_RIGHT_OF_CENTER => "UE_SPEAKER_FRONT_RIGHT_OF_CENTER",
        SPEAKER_BACK_CENTER => "UE_SPEAKER_BACK_CENTER",
        SPEAKER_SIDE_LEFT => "UE_SPEAKER_SIDE_LEFT",
        SPEAKER_SIDE_RIGHT => "UE_SPEAKER_SIDE_RIGHT",
        SPEAKER_TOP_CENTER => "UE_SPEAKER_TOP_CENTER",
        SPEAKER_TOP_FRONT_LEFT => "UE_SPEAKER_TOP_FRONT_LEFT",
        SPEAKER_TOP_FRONT_CENTER => "UE_SPEAKER_TOP_FRONT_CENTER",
        SPEAKER_TOP_FRONT_RIGHT => "UE_SPEAKER_TOP_FRONT_RIGHT",
        SPEAKER_TOP_BACK_LEFT => "UE_SPEAKER_TOP_BACK_LEFT",
        SPEAKER_TOP_BACK_CENTER => "UE_SPEAKER_TOP_BACK_CENTER",
        SPEAKER_TOP_BACK_RIGHT => "UE_SPEAKER_TOP_BACK_RIGHT",
        _ => "Unknown WavBitMask",
    }
}

/// Return the friendly common-format name for a channel mask.
pub fn lex_to_string_common_format(in_channel_mask: u32) -> &'static str {
    for (bitfield, name) in COMMON_FORMATS {
        if bitfield == in_channel_mask {
            return name;
        }
    }
    "Unknown WavFormat"
}

/// Return the friendly common-format name for channel names.
pub fn lex_to_string_common_format_ids(in_channel_ids: &[&str]) -> &'static str {
    let mut channels = Vec::new();
    if channel_id_to_mixer_channels(in_channel_ids, &mut channels) {
        return lex_to_string_common_format(mixer_channels_to_channel_mask(&channels));
    }
    "Unknown WavFormat"
}

/// Return the friendly common-format name for channel types.
pub fn lex_to_string_common_format_channels(channels: &[EAudioMixerChannel]) -> &'static str {
    lex_to_string_common_format(mixer_channels_to_channel_mask(channels))
}

/// Return the short acronym for one channel type.
pub fn lex_to_short_string(in_channel: EAudioMixerChannel) -> &'static str {
    if in_channel == EAudioMixerChannel::LowFrequency {
        return "LFE";
    }
    match in_channel {
        EAudioMixerChannel::FrontLeft => "FL",
        EAudioMixerChannel::FrontRight => "FR",
        EAudioMixerChannel::FrontCenter => "FC",
        EAudioMixerChannel::BackLeft => "BL",
        EAudioMixerChannel::BackRight => "BR",
        EAudioMixerChannel::FrontLeftOfCenter => "FLC",
        EAudioMixerChannel::FrontRightOfCenter => "FRC",
        EAudioMixerChannel::BackCenter => "BC",
        EAudioMixerChannel::SideLeft => "SL",
        EAudioMixerChannel::SideRight => "SR",
        EAudioMixerChannel::TopCenter => "TC",
        EAudioMixerChannel::TopFrontLeft => "TFL",
        EAudioMixerChannel::TopFrontCenter => "TFC",
        EAudioMixerChannel::TopFrontRight => "TFR",
        EAudioMixerChannel::TopBackLeft => "TBL",
        EAudioMixerChannel::TopBackCenter => "TBC",
        EAudioMixerChannel::TopBackRight => "TBR",
        EAudioMixerChannel::LowFrequency => "LFE",
        _ => "Unknown",
    }
}

/// Format a channel mask using full channel names.
pub fn make_pretty_string_channel_mask(in_channel_mask: u32) -> String {
    make_pretty_string_channels(&channel_mask_to_mixer_channels(in_channel_mask))
}

/// Format a channel list using full channel names.
pub fn make_pretty_string_channels(in_channels: &[EAudioMixerChannel]) -> String {
    in_channels
        .iter()
        .map(|channel| channel.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Format channel names using their original text.
pub fn make_pretty_string_ids(in_channel_ids: &[&str]) -> String {
    in_channel_ids.join(", ")
}

/// Format a channel mask using short channel names.
pub fn make_pretty_short_string_channel_mask(in_channel_mask: u32) -> String {
    make_pretty_short_string_channels(&channel_mask_to_mixer_channels(in_channel_mask))
}

/// Format a channel list using short channel names.
pub fn make_pretty_short_string_channels(channels: &[EAudioMixerChannel]) -> String {
    channels
        .iter()
        .map(|channel| lex_to_short_string(*channel))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Format channel names using short names when they convert cleanly.
pub fn make_pretty_short_string_ids(in_channel_ids: &[&str]) -> String {
    let mut channels = Vec::new();
    if channel_id_to_mixer_channels(in_channel_ids, &mut channels) {
        return make_pretty_short_string_channels(&channels);
    }
    make_pretty_string_ids(in_channel_ids)
}

/// Convert a channel mask into channel types.
pub fn channel_mask_to_mixer_channels(in_channel_mask: u32) -> Vec<EAudioMixerChannel> {
    let mut channels = Vec::new();
    for index in 0..EAudioMixerChannel::ChannelTypeCount as i32 {
        if in_channel_mask & (1u32 << index) != 0 {
            channels.push(channel_from_index(index));
        }
    }
    channels
}

/// Convert a single speaker bit into a channel type.
pub fn channel_mask_to_mixer_channel(in_channel_mask: u32) -> EAudioMixerChannel {
    assert_eq!(
        in_channel_mask.count_ones(),
        1,
        "Speaker mask must contain exactly one bit"
    );
    let bit_index = 31 - in_channel_mask.leading_zeros() as i32;
    if bit_index >= EAudioMixerChannel::ChannelTypeCount as i32 {
        EAudioMixerChannel::Unknown
    } else {
        channel_from_index(bit_index)
    }
}

/// Convert channel types into a channel mask.
pub fn mixer_channels_to_channel_mask(channels: &[EAudioMixerChannel]) -> u32 {
    let mut channel_mask = 0u32;
    for &channel in channels {
        channel_mask |= 1u32 << channel_index(channel);
    }
    channel_mask
}

/// Map a channel count to a common channel mask.
pub fn num_channels_to_common_channel_mask(in_num_channels: i32) -> Option<u32> {
    match in_num_channels {
        1 => Some(COMMON_MONO),
        2 => Some(COMMON_STEREO),
        3 => Some(COMMON_STEREO_2_1),
        4 => Some(COMMON_QUAD_BACK),
        5 => Some(COMMON_SURROUND_5_0),
        6 => Some(COMMON_SURROUND_5_1),
        7 => Some(COMMON_SURROUND_7_0),
        8 => Some(COMMON_SURROUND_7_1),
        12 => Some(COMMON_SURROUND_7_1_4),
        _ => None,
    }
}

/// Map a channel count to channel types.
pub fn num_channels_to_mixer_channels(in_num_channels: i32) -> Option<Vec<EAudioMixerChannel>> {
    num_channels_to_common_channel_mask(in_num_channels).map(channel_mask_to_mixer_channels)
}

/// Return the cached channel list for up to eight channels.
pub fn num_channels_to_mixer_channels_ref(in_num_channels: i32) -> &'static [EAudioMixerChannel] {
    assert!(
        in_num_channels > 0 && in_num_channels <= 8,
        "Channel count is outside the cached range"
    );
    match in_num_channels {
        1 => &[EAudioMixerChannel::FrontCenter],
        2 => &[
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight,
        ],
        3 => &[
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight,
            EAudioMixerChannel::LowFrequency,
        ],
        4 => &[
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight,
            EAudioMixerChannel::BackLeft,
            EAudioMixerChannel::BackRight,
        ],
        5 => &[
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight,
            EAudioMixerChannel::FrontCenter,
            EAudioMixerChannel::BackLeft,
            EAudioMixerChannel::BackRight,
        ],
        6 => &[
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight,
            EAudioMixerChannel::FrontCenter,
            EAudioMixerChannel::LowFrequency,
            EAudioMixerChannel::BackLeft,
            EAudioMixerChannel::BackRight,
        ],
        7 => &[
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight,
            EAudioMixerChannel::FrontCenter,
            EAudioMixerChannel::BackLeft,
            EAudioMixerChannel::BackRight,
            EAudioMixerChannel::SideLeft,
            EAudioMixerChannel::SideRight,
        ],
        _ => &[
            EAudioMixerChannel::FrontLeft,
            EAudioMixerChannel::FrontRight,
            EAudioMixerChannel::FrontCenter,
            EAudioMixerChannel::LowFrequency,
            EAudioMixerChannel::BackLeft,
            EAudioMixerChannel::BackRight,
            EAudioMixerChannel::SideLeft,
            EAudioMixerChannel::SideRight,
        ],
    }
}

/// Convert channel names into channel types.
pub fn channel_id_to_mixer_channels(
    in_channel_ids: &[&str],
    out_channels: &mut Vec<EAudioMixerChannel>,
) -> bool {
    let mut result = true;
    out_channels.clear();
    for &name in in_channel_ids {
        if let Some(channel) = EAudioMixerChannel::from_name(name) {
            out_channels.push(channel);
        } else {
            result = false;
            out_channels.push(EAudioMixerChannel::Unknown);
        }
    }
    result
}

/// Convert channel types into channel names.
pub fn mixer_channel_to_channel_ids(
    in_mixer_channels: &[EAudioMixerChannel],
    out_channel_ids: &mut Vec<String>,
) {
    out_channel_ids.clear();
    for &channel in in_mixer_channels {
        out_channel_ids.push(channel.to_string().to_string());
    }
}

/// Return the legacy speaker name.
pub fn lex_to_string_speaker(speaker: EAudioSpeakers) -> &'static str {
    match speaker {
        EAudioSpeakers::FrontLeft => "SPEAKER_FrontLeft",
        EAudioSpeakers::FrontRight => "SPEAKER_FrontRight",
        EAudioSpeakers::FrontCenter => "SPEAKER_FrontCenter",
        EAudioSpeakers::LowFrequency => "SPEAKER_LowFrequency",
        EAudioSpeakers::LeftSurround => "SPEAKER_LeftSurround",
        EAudioSpeakers::RightSurround => "SPEAKER_RightSurround",
        EAudioSpeakers::LeftBack => "SPEAKER_LeftBack",
        EAudioSpeakers::RightBack => "SPEAKER_RightBack",
        EAudioSpeakers::Count => "SPEAKER_Count",
    }
}

/// Return the legacy speaker short name.
pub fn lex_to_short_string_speaker(speaker: EAudioSpeakers) -> &'static str {
    match speaker {
        EAudioSpeakers::FrontLeft => "FL",
        EAudioSpeakers::FrontRight => "FR",
        EAudioSpeakers::FrontCenter => "FC",
        EAudioSpeakers::LowFrequency => "LFE",
        EAudioSpeakers::LeftSurround => "SL",
        EAudioSpeakers::RightSurround => "SR",
        EAudioSpeakers::LeftBack => "BL",
        EAudioSpeakers::RightBack => "BR",
        EAudioSpeakers::Count => "Unknown",
    }
}

/// Format legacy speakers using full names.
pub fn make_pretty_string_speakers(speakers: &[EAudioSpeakers]) -> String {
    speakers
        .iter()
        .map(|speaker| lex_to_string_speaker(*speaker))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Format legacy speakers using short names.
pub fn make_pretty_short_string_speakers(speakers: &[EAudioSpeakers]) -> String {
    speakers
        .iter()
        .map(|speaker| lex_to_short_string_speaker(*speaker))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Convert a channel mask into legacy speakers.
pub fn channel_mask_to_speakers(in_channel_mask: u32) -> Vec<EAudioSpeakers> {
    let lookup = [
        (SPEAKER_FRONT_LEFT, EAudioSpeakers::FrontLeft),
        (SPEAKER_FRONT_RIGHT, EAudioSpeakers::FrontRight),
        (SPEAKER_FRONT_CENTER, EAudioSpeakers::FrontCenter),
        (SPEAKER_LOW_FREQUENCY, EAudioSpeakers::LowFrequency),
        (SPEAKER_BACK_LEFT, EAudioSpeakers::LeftBack),
        (SPEAKER_BACK_RIGHT, EAudioSpeakers::RightBack),
        (SPEAKER_SIDE_LEFT, EAudioSpeakers::LeftSurround),
        (SPEAKER_SIDE_RIGHT, EAudioSpeakers::RightSurround),
    ];
    let mut speakers = Vec::new();
    for (bit, speaker) in lookup {
        if in_channel_mask & bit != 0 {
            speakers.push(speaker);
        }
    }
    speakers
}

/// Convert legacy speakers into a channel mask.
pub fn speakers_to_channel_mask(speakers: &[EAudioSpeakers]) -> u32 {
    let lookup = [
        (SPEAKER_FRONT_LEFT, EAudioSpeakers::FrontLeft),
        (SPEAKER_FRONT_RIGHT, EAudioSpeakers::FrontRight),
        (SPEAKER_FRONT_CENTER, EAudioSpeakers::FrontCenter),
        (SPEAKER_LOW_FREQUENCY, EAudioSpeakers::LowFrequency),
        (SPEAKER_BACK_LEFT, EAudioSpeakers::LeftBack),
        (SPEAKER_BACK_RIGHT, EAudioSpeakers::RightBack),
        (SPEAKER_SIDE_LEFT, EAudioSpeakers::LeftSurround),
        (SPEAKER_SIDE_RIGHT, EAudioSpeakers::RightSurround),
    ];
    let mut mask = 0u32;
    for &speaker in speakers {
        for (bit, candidate) in lookup {
            if candidate == speaker {
                mask |= bit;
                break;
            }
        }
    }
    mask
}

/// Convert legacy speakers into channel types.
pub fn speakers_to_mixer_channels(speakers: &[EAudioSpeakers]) -> Vec<EAudioMixerChannel> {
    channel_mask_to_mixer_channels(speakers_to_channel_mask(speakers))
}

/// Convert channel types into legacy speakers.
pub fn mixer_channels_to_speakers(
    in_channel_ids: &[EAudioMixerChannel],
    out_speakers: &mut Vec<EAudioSpeakers>,
) -> bool {
    let mut all_converted = true;
    out_speakers.clear();
    for &channel in in_channel_ids {
        let speaker = match channel {
            EAudioMixerChannel::FrontLeft => Some(EAudioSpeakers::FrontLeft),
            EAudioMixerChannel::FrontRight => Some(EAudioSpeakers::FrontRight),
            EAudioMixerChannel::FrontCenter => Some(EAudioSpeakers::FrontCenter),
            EAudioMixerChannel::LowFrequency => Some(EAudioSpeakers::LowFrequency),
            EAudioMixerChannel::SideLeft => Some(EAudioSpeakers::LeftSurround),
            EAudioMixerChannel::SideRight => Some(EAudioSpeakers::RightSurround),
            EAudioMixerChannel::BackLeft => Some(EAudioSpeakers::LeftBack),
            EAudioMixerChannel::BackRight => Some(EAudioSpeakers::RightBack),
            _ => None,
        };
        if let Some(speaker) = speaker {
            out_speakers.push(speaker);
        } else {
            all_converted = false;
            out_speakers.push(EAudioSpeakers::FrontLeft);
        }
    }
    all_converted
}

/// Convert a channel type index to its enum value.
fn channel_from_index(index: i32) -> EAudioMixerChannel {
    match index {
        0 => EAudioMixerChannel::FrontLeft,
        1 => EAudioMixerChannel::FrontRight,
        2 => EAudioMixerChannel::FrontCenter,
        3 => EAudioMixerChannel::LowFrequency,
        4 => EAudioMixerChannel::BackLeft,
        5 => EAudioMixerChannel::BackRight,
        6 => EAudioMixerChannel::FrontLeftOfCenter,
        7 => EAudioMixerChannel::FrontRightOfCenter,
        8 => EAudioMixerChannel::BackCenter,
        9 => EAudioMixerChannel::SideLeft,
        10 => EAudioMixerChannel::SideRight,
        11 => EAudioMixerChannel::TopCenter,
        12 => EAudioMixerChannel::TopFrontLeft,
        13 => EAudioMixerChannel::TopFrontCenter,
        14 => EAudioMixerChannel::TopFrontRight,
        15 => EAudioMixerChannel::TopBackLeft,
        16 => EAudioMixerChannel::TopBackCenter,
        17 => EAudioMixerChannel::TopBackRight,
        18 => EAudioMixerChannel::Unknown,
        _ => EAudioMixerChannel::Unknown,
    }
}

/// Return the bit index for a channel type.
fn channel_index(channel: EAudioMixerChannel) -> u32 {
    match channel {
        EAudioMixerChannel::FrontLeft => 0,
        EAudioMixerChannel::FrontRight => 1,
        EAudioMixerChannel::FrontCenter => 2,
        EAudioMixerChannel::LowFrequency => 3,
        EAudioMixerChannel::BackLeft => 4,
        EAudioMixerChannel::BackRight => 5,
        EAudioMixerChannel::FrontLeftOfCenter => 6,
        EAudioMixerChannel::FrontRightOfCenter => 7,
        EAudioMixerChannel::BackCenter => 8,
        EAudioMixerChannel::SideLeft => 9,
        EAudioMixerChannel::SideRight => 10,
        EAudioMixerChannel::TopCenter => 11,
        EAudioMixerChannel::TopFrontLeft => 12,
        EAudioMixerChannel::TopFrontCenter => 13,
        EAudioMixerChannel::TopFrontRight => 14,
        EAudioMixerChannel::TopBackLeft => 15,
        EAudioMixerChannel::TopBackCenter => 16,
        EAudioMixerChannel::TopBackRight => 17,
        EAudioMixerChannel::Unknown => 18,
        EAudioMixerChannel::ChannelTypeCount => 19,
    }
}
