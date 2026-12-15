/// Sound-file error codes and display strings.
pub mod sound_file_error {
    /// Error codes returned by sound file operations.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Type {
        None,
        InvalidSoundFile,
        InvalidSoundFileHandle,
        BadEncodingQuality,
        FailedToLoadByteData,
        AlreadyOpened,
        AlreadyHasData,
        InvalidData,
        FileDoesntExist,
        InvalidInputFormat,
        InvalidChannelMap,
        FailedToOpen,
        FailedToSeek,
        AlreadyInitialized,
        Loading,
        InvalidState,
        InvalidChunk,
        Unknown,
    }

    /// Return the display name for an error code.
    pub fn to_string(sound_file_error: Type) -> &'static str {
        match sound_file_error {
            Type::None => "NONE",
            Type::InvalidSoundFile => "INVALID_SOUND_FILE",
            Type::InvalidSoundFileHandle => "INVALID_SOUND_FILE_HANDLE",
            Type::BadEncodingQuality => "BAD_ENCODING_QUALITY",
            Type::FailedToLoadByteData => "FAILED_TO_LOAD_BYTE_DATA",
            Type::AlreadyOpened => "ALREADY_OPENED",
            Type::AlreadyHasData => "ALREADY_HAS_DATA",
            Type::InvalidData => "INVALID_DATA",
            Type::FileDoesntExist => "FILE_DOESNT_EXIST",
            Type::InvalidInputFormat => "INVALID_INPUT_FORMAT",
            Type::InvalidChannelMap => "INVALID_CHANNEL_MAP",
            Type::FailedToOpen => "FAILED_TO_OPEN",
            Type::FailedToSeek => "FAILED_TO_SEEK",
            Type::AlreadyInitialized => "ALREADY_INITIALIZED",
            Type::Loading => "LOADING",
            Type::InvalidState => "INVALID_STATE",
            Type::Unknown | Type::InvalidChunk => "UNKNOWN",
        }
    }
}

/// Seek origins supported by sound file handles.
pub mod sound_file_seek_mode {
    /// Seek origin values.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Type {
        FromStart,
        FromCurrent,
        FromEnd,
    }
}

/// Sound-file format flags and major/minor display helpers.
pub mod sound_file_format {
    pub const WAV: i32 = 0x010000;
    pub const AIFF: i32 = 0x020000;
    pub const FLAC: i32 = 0x170000;
    pub const OGG: i32 = 0x200000;

    pub const PCM_SIGNED_8: i32 = 0x0001;
    pub const PCM_SIGNED_16: i32 = 0x0002;
    pub const PCM_SIGNED_24: i32 = 0x0003;
    pub const PCM_SIGNED_32: i32 = 0x0004;
    pub const PCM_UNSIGNED_8: i32 = 0x0005;
    pub const PCM_FLOAT: i32 = 0x0006;
    pub const PCM_DOUBLE: i32 = 0x0007;
    pub const MU_LAW: i32 = 0x0010;
    pub const A_LAW: i32 = 0x0011;
    pub const IMA_ADPCM: i32 = 0x0012;
    pub const MS_ADPCM: i32 = 0x0013;
    pub const GSM_610: i32 = 0x0020;
    pub const G721_32: i32 = 0x0030;
    pub const G723_24: i32 = 0x0031;
    pub const G723_40: i32 = 0x0032;
    pub const DWVW_12: i32 = 0x0040;
    pub const DMVW_16: i32 = 0x0041;
    pub const DMVW_24: i32 = 0x0042;
    pub const DMVW_N: i32 = 0x0043;
    pub const VORBIS: i32 = 0x0060;
    pub const OPUS: i32 = 0x0064;

    pub const ENDIAN_FILE: i32 = 0x00000000;
    pub const ENDIAN_LITTLE: i32 = 0x10000000;
    pub const ENDIAN_BIG: i32 = 0x20000000;
    pub const ENDIAN_CPU: i32 = 0x30000000;

    pub const MINOR_FORMAT_MASK: i32 = 0x0000FFFF;
    pub const MAJOR_FORMAT_MASK: i32 = 0x0FFF0000;
    pub const ENDIAN_MASK: i32 = 0x30000000;

    /// Return the major format name from combined format flags.
    pub fn to_string_major(format_flags: i32) -> &'static str {
        match format_flags & MAJOR_FORMAT_MASK {
            WAV => "WAV",
            AIFF => "AIFF",
            FLAC => "FLAC",
            OGG => "OGG",
            _ => "INVALID",
        }
    }

    /// Return the minor format name from combined format flags.
    pub fn to_string_minor(format_flags: i32) -> &'static str {
        match format_flags & MINOR_FORMAT_MASK {
            PCM_SIGNED_8 => "PCM_SIGNED_8",
            PCM_SIGNED_16 => "PCM_SIGNED_16",
            PCM_SIGNED_24 => "PCM_SIGNED_24",
            PCM_SIGNED_32 => "PCM_SIGNED_32",
            PCM_UNSIGNED_8 => "PCM_UNSIGNED_8",
            PCM_FLOAT => "PCM_FLOAT",
            PCM_DOUBLE => "PCM_DOUBLE",
            MU_LAW => "MU_LAW",
            A_LAW => "A_LAW",
            IMA_ADPCM => "IMA_ADPCM",
            MS_ADPCM => "MS_ADPCM",
            GSM_610 => "GSM_610",
            G721_32 => "G721_32",
            G723_24 => "G723_24",
            G723_40 => "G723_40",
            DWVW_12 => "DWVW_12",
            DMVW_16 => "DMVW_16",
            DMVW_24 => "DMVW_24",
            DMVW_N => "DMVW_N",
            VORBIS => "VORBIS",
            OPUS => "OPUS",
            _ => "INVALID",
        }
    }
}

/// Intended output channel mappings for sound files.
pub mod sound_file_channel_map {
    /// Channel map entries passed to sound file APIs.
    #[repr(u32)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Type {
        Invalid = 0,
        Mono,
        Left,
        Right,
        Center,
        FrontLeft,
        FrontRight,
        FrontCenter,
        BackCenter,
        BackLeft,
        BackRight,
        Lfe,
        LeftCenter,
        RightCenter,
        SideLeft,
        SideRight,
        TopCenter,
        TopFrontLeft,
        TopFrontRight,
        TopFrontCenter,
        TopBackLeft,
        TopBackRight,
        TopBackCenter,
    }

    /// Return the display name for a channel map entry.
    pub fn to_string(channel_map: Type) -> &'static str {
        match channel_map {
            Type::Invalid => "INVALID",
            Type::Mono => "MONO",
            Type::Left => "LEFT",
            Type::Right => "RIGHT",
            Type::Center => "CENTER",
            Type::FrontLeft => "FRONT_LEFT",
            Type::FrontRight => "FRONT_RIGHT",
            Type::FrontCenter => "FRONT_CENTER",
            Type::BackCenter => "BACK_CENTER",
            Type::BackLeft => "BACK_LEFT",
            Type::BackRight => "BACK_RIGHT",
            Type::Lfe => "LFE",
            Type::LeftCenter => "LEFT_CENTER",
            Type::RightCenter => "RIGHT_CENTER",
            Type::SideLeft => "SIDE_LEFT",
            Type::SideRight => "SIDE_RIGHT",
            Type::TopCenter => "TOP_CENTER",
            Type::TopFrontLeft => "TOP_FRONT_LEFT",
            Type::TopFrontRight => "TOP_FRONT_RIGHT",
            Type::TopFrontCenter => "TOP_FRONT_CENTER",
            Type::TopBackLeft => "TOP_BACK_LEFT",
            Type::TopBackRight => "TOP_BACK_RIGHT",
            Type::TopBackCenter => "TOP_BACK_CENTER",
        }
    }
}

/// File open modes for sound file handles.
pub mod sound_file_open_mode {
    /// Open mode flags.
    #[repr(u32)]
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Type {
        Unknown = 0x0,
        Reading = 0x10,
        Writing = 0x20,
    }
}

/// Lifecycle states of a sound file handle.
pub mod sound_file_state {
    /// Sound file handle states.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Type {
        Uninitialized,
        Initialized,
        Loading,
        Loaded,
        Streaming,
        Writing,
        HasError,
    }
}
