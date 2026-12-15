/// Maximum number of mixer output channels in the 7.1 layout.
pub const AUDIO_MIXER_MAX_OUTPUT_CHANNELS: usize = 8;

/// Number of channels in a first-order ambisonic mix.
pub const NUM_FIRST_ORDER_AMBISONIC_CHANNELS: usize = 4;

/// Speaker or sound-file channel types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum EAudioMixerChannel {
    #[default]
    FrontLeft,
    FrontRight,
    FrontCenter,
    LowFrequency,
    BackLeft,
    BackRight,
    FrontLeftOfCenter,
    FrontRightOfCenter,
    BackCenter,
    SideLeft,
    SideRight,
    TopCenter,
    TopFrontLeft,
    TopFrontCenter,
    TopFrontRight,
    TopBackLeft,
    TopBackCenter,
    TopBackRight,
    Unknown,
    ChannelTypeCount,
}

impl EAudioMixerChannel {
    /// Return the engine string name for a channel type.
    pub fn to_string(self) -> &'static str {
        match self {
            Self::FrontLeft => "FrontLeft",
            Self::FrontRight => "FrontRight",
            Self::FrontCenter => "FrontCenter",
            Self::LowFrequency => "LowFrequency",
            Self::BackLeft => "BackLeft",
            Self::BackRight => "BackRight",
            Self::FrontLeftOfCenter => "FrontLeftOfCenter",
            Self::FrontRightOfCenter => "FrontRightOfCenter",
            Self::BackCenter => "BackCenter",
            Self::SideLeft => "SideLeft",
            Self::SideRight => "SideRight",
            Self::TopCenter => "TopCenter",
            Self::TopFrontLeft => "TopFrontLeft",
            Self::TopFrontCenter => "TopFrontCenter",
            Self::TopFrontRight => "TopFrontRight",
            Self::TopBackLeft => "TopBackLeft",
            Self::TopBackCenter => "TopBackCenter",
            Self::TopBackRight => "TopBackRight",
            Self::Unknown => "Unknown",
            Self::ChannelTypeCount => "UNSUPPORTED",
        }
    }

    /// Parse a channel type from its engine string name.
    pub fn from_name(name: &str) -> Option<Self> {
        let channels = [
            Self::FrontLeft,
            Self::FrontRight,
            Self::FrontCenter,
            Self::LowFrequency,
            Self::BackLeft,
            Self::BackRight,
            Self::FrontLeftOfCenter,
            Self::FrontRightOfCenter,
            Self::BackCenter,
            Self::SideLeft,
            Self::SideRight,
            Self::TopCenter,
            Self::TopFrontLeft,
            Self::TopFrontCenter,
            Self::TopFrontRight,
            Self::TopBackLeft,
            Self::TopBackCenter,
            Self::TopBackRight,
            Self::Unknown,
        ];
        channels
            .into_iter()
            .find(|channel| channel.to_string() == name)
    }
}

/// Return the default channel type at a mixer output index.
pub fn get_channel_type_at_index(index: i32) -> Option<EAudioMixerChannel> {
    let default_order = [
        EAudioMixerChannel::FrontLeft,
        EAudioMixerChannel::FrontRight,
        EAudioMixerChannel::FrontCenter,
        EAudioMixerChannel::LowFrequency,
        EAudioMixerChannel::SideLeft,
        EAudioMixerChannel::SideRight,
        EAudioMixerChannel::BackLeft,
        EAudioMixerChannel::BackRight,
    ];
    if index < 0 || index >= AUDIO_MIXER_MAX_OUTPUT_CHANNELS as i32 {
        return None;
    }
    Some(default_order[index as usize])
}

/// Return the loudness weight of one channel type.
pub fn get_channel_weight(in_type: EAudioMixerChannel) -> f32 {
    match in_type {
        EAudioMixerChannel::LowFrequency => 0.0,
        EAudioMixerChannel::BackLeft
        | EAudioMixerChannel::BackRight
        | EAudioMixerChannel::SideLeft
        | EAudioMixerChannel::SideRight => std::f32::consts::SQRT_2,
        _ => 1.0,
    }
}

/// Return channel weights for a list of channel types.
pub fn get_channel_weights(in_types: &[EAudioMixerChannel]) -> Vec<f32> {
    in_types
        .iter()
        .map(|channel| get_channel_weight(*channel))
        .collect()
}

/// Return loudness weights for first-order ambisonic channels.
pub fn get_first_order_ambisonic_channel_weights() -> Vec<f32> {
    let mut weights = vec![0.0; NUM_FIRST_ORDER_AMBISONIC_CHANNELS];
    weights[0] = 1.0;
    weights
}
