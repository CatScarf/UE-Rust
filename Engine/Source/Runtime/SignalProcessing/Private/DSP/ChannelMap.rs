pub const CHANNEL_MAP_MAX_NUM_CHANNELS: usize = 8;
pub const CHANNEL_MAP_VORBIS_NUM_CHANNELS: usize = 6;

const MONO_UP_MIX_LINEAR: f32 = 0.5;
const MONO_UP_MIX_EQUAL_POWER: f32 = 0.707;
const MONO_UP_MIX_FULL_VOLUME: f32 = 1.0;

/// Order of gain coefficients in a channel map.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EChannelMapOrder {
    #[default]
    OutputMajorOrder,
    InputMajorOrder,
}

/// Mono-to-front-pair upmix method.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EChannelMapMonoUpmixMethod {
    #[default]
    Linear,
    EqualPower,
    FullVolume,
}

/// Parameters for creating a 2D channel map.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FChannelMapParams {
    pub num_input_channels: i32,
    pub num_output_channels: i32,
    pub order: EChannelMapOrder,
    pub mono_upmix_method: EChannelMapMonoUpmixMethod,
    pub b_is_center_channel_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ESpeaker {
    FrontLeft = 0,
    FrontRight = 1,
    FrontCenter = 2,
    LowFrequency = 3,
    SideLeft = 4,
    SideRight = 5,
    BackLeft = 6,
    BackRight = 7,
}

const fn plays_only(speaker: ESpeaker) -> [f32; 8] {
    let mut gains = [0.0f32; 8];
    gains[speaker as usize] = 1.0;
    gains
}

const TO_MONO_MATRIX: [[f32; 8]; 1] = [[0.707, 0.707, 1.0, 0.0, 0.5, 0.5, 0.5, 0.5]];

const TO_STEREO_MATRIX: [[f32; 8]; 2] = [
    [1.0, 0.0, 0.707, 0.0, 0.707, 0.0, 0.707, 0.0],
    [0.0, 1.0, 0.707, 0.0, 0.0, 0.707, 0.0, 0.707],
];

const TO_TRI_MATRIX: [[f32; 8]; 3] = [
    [1.0, 0.0, 0.0, 0.0, 0.707, 0.0, 0.707, 0.0],
    [0.0, 1.0, 0.0, 0.0, 0.0, 0.707, 0.0, 0.707],
    plays_only(ESpeaker::FrontCenter),
];

const TO_QUAD_MATRIX: [[f32; 8]; 4] = [
    [1.0, 0.0, 0.707, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.707, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0],
];

const TO_FIVE_MATRIX: [[f32; 8]; 5] = [
    plays_only(ESpeaker::FrontLeft),
    plays_only(ESpeaker::FrontRight),
    plays_only(ESpeaker::FrontCenter),
    [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0],
];

const TO_FIVE_POINT_ONE_MATRIX: [[f32; 8]; 6] = [
    plays_only(ESpeaker::FrontLeft),
    plays_only(ESpeaker::FrontRight),
    plays_only(ESpeaker::FrontCenter),
    plays_only(ESpeaker::LowFrequency),
    [0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0],
];

const TO_HEX_MATRIX: [[f32; 8]; 7] = [
    [1.0, 0.0, 0.707, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.707, 0.0, 0.0, 0.0, 0.0, 0.0],
    plays_only(ESpeaker::BackLeft),
    plays_only(ESpeaker::LowFrequency),
    plays_only(ESpeaker::BackRight),
    plays_only(ESpeaker::SideLeft),
    plays_only(ESpeaker::SideRight),
];

const TO_SEVEN_POINT_ONE_MATRIX: [[f32; 8]; 8] = [
    plays_only(ESpeaker::FrontLeft),
    plays_only(ESpeaker::FrontRight),
    plays_only(ESpeaker::FrontCenter),
    plays_only(ESpeaker::LowFrequency),
    plays_only(ESpeaker::SideLeft),
    plays_only(ESpeaker::SideRight),
    plays_only(ESpeaker::BackLeft),
    plays_only(ESpeaker::BackRight),
];

const VORBIS_INPUT_SPEAKERS: [ESpeaker; 6] = [
    ESpeaker::FrontLeft,
    ESpeaker::FrontCenter,
    ESpeaker::FrontRight,
    ESpeaker::SideLeft,
    ESpeaker::SideRight,
    ESpeaker::LowFrequency,
];

const VORBIS_TO_MONO_MATRIX: [[f32; 8]; 1] = [[0.707, 0.707, 1.0, 0.0, 0.5, 0.5, 0.0, 0.0]];

const VORBIS_TO_STEREO_MATRIX: [[f32; 8]; 2] = [
    [1.0, 0.0, 0.707, 0.0, 0.707, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.707, 0.0, 0.0, 0.707, 0.0, 0.0],
];

const VORBIS_TO_TRI_MATRIX: [[f32; 8]; 3] = [
    [1.0, 0.0, 0.0, 0.0, 0.707, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0, 0.0, 0.707, 0.0, 0.0],
    plays_only(ESpeaker::FrontCenter),
];

const VORBIS_TO_QUAD_MATRIX: [[f32; 8]; 4] = [
    [1.0, 0.0, 0.707, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.707, 0.0, 0.0, 0.0, 0.0, 0.0],
    plays_only(ESpeaker::SideLeft),
    plays_only(ESpeaker::SideRight),
];

const VORBIS_TO_FIVE_MATRIX: [[f32; 8]; 5] = [
    plays_only(ESpeaker::FrontLeft),
    plays_only(ESpeaker::FrontRight),
    plays_only(ESpeaker::FrontCenter),
    plays_only(ESpeaker::SideLeft),
    plays_only(ESpeaker::SideRight),
];

const VORBIS_TO_FIVE_POINT_ONE_MATRIX: [[f32; 8]; 6] = [
    plays_only(ESpeaker::FrontLeft),
    plays_only(ESpeaker::FrontRight),
    plays_only(ESpeaker::FrontCenter),
    plays_only(ESpeaker::LowFrequency),
    plays_only(ESpeaker::SideLeft),
    plays_only(ESpeaker::SideRight),
];

const VORBIS_TO_HEX_MATRIX: [[f32; 8]; 7] = [
    [1.0, 0.0, 0.707, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.707, 0.0, 0.0, 0.0, 0.0, 0.0],
    [0.0; 8],
    plays_only(ESpeaker::LowFrequency),
    [0.0; 8],
    plays_only(ESpeaker::SideLeft),
    plays_only(ESpeaker::SideRight),
];

const VORBIS_TO_SEVEN_POINT_ONE_MATRIX: [[f32; 8]; 8] = [
    plays_only(ESpeaker::FrontLeft),
    plays_only(ESpeaker::FrontRight),
    plays_only(ESpeaker::FrontCenter),
    plays_only(ESpeaker::LowFrequency),
    [0.0; 8],
    [0.0; 8],
    plays_only(ESpeaker::SideLeft),
    plays_only(ESpeaker::SideRight),
];

/// Return the generic output-major matrix for an output channel count.
fn output_channel_matrix(in_num_output_channels: usize) -> &'static [[f32; 8]] {
    match in_num_output_channels {
        1 => &TO_MONO_MATRIX,
        2 => &TO_STEREO_MATRIX,
        3 => &TO_TRI_MATRIX,
        4 => &TO_QUAD_MATRIX,
        5 => &TO_FIVE_MATRIX,
        6 => &TO_FIVE_POINT_ONE_MATRIX,
        7 => &TO_HEX_MATRIX,
        8 => &TO_SEVEN_POINT_ONE_MATRIX,
        _ => &[],
    }
}

/// Return the Vorbis output-major matrix for an output channel count.
fn vorbis_channel_matrix(in_num_output_channels: usize) -> &'static [[f32; 8]] {
    match in_num_output_channels {
        1 => &VORBIS_TO_MONO_MATRIX,
        2 => &VORBIS_TO_STEREO_MATRIX,
        3 => &VORBIS_TO_TRI_MATRIX,
        4 => &VORBIS_TO_QUAD_MATRIX,
        5 => &VORBIS_TO_FIVE_MATRIX,
        6 => &VORBIS_TO_FIVE_POINT_ONE_MATRIX,
        7 => &VORBIS_TO_HEX_MATRIX,
        8 => &VORBIS_TO_SEVEN_POINT_ONE_MATRIX,
        _ => &[],
    }
}

/// Return whether both channel counts fit the supported maps.
fn ensure_valid_channel_counts(in_channels: i32, out_channels: i32) -> bool {
    in_channels > 0
        && in_channels <= CHANNEL_MAP_MAX_NUM_CHANNELS as i32
        && out_channels > 0
        && out_channels <= CHANNEL_MAP_MAX_NUM_CHANNELS as i32
}

/// Append a generic multichannel input map in output-major order.
fn create_2d_generic_input_channel_map(
    in_input_channels: i32,
    in_output_channels: i32,
    out_channel_map: &mut Vec<f32>,
) -> bool {
    let matrix = output_channel_matrix(in_output_channels as usize);
    if matrix.is_empty() {
        return false;
    }
    for input_channel in 0..in_input_channels {
        let speaker = input_channel as usize;
        for output_channel in 0..in_output_channels {
            if let Some(row) = matrix.get(output_channel as usize) {
                out_channel_map.push(row.get(speaker).copied().unwrap_or(0.0));
            }
        }
    }
    true
}

/// Append a mono input map with the requested upmix method.
fn create_2d_mono_input_channel_map(
    in_output_channels: i32,
    mono_upmix_method: EChannelMapMonoUpmixMethod,
    b_is_center_channel_only: bool,
    out_channel_map: &mut Vec<f32>,
) -> bool {
    if in_output_channels == 1 {
        out_channel_map.push(1.0);
        return true;
    }
    if (in_output_channels == 3 || in_output_channels > 4) && b_is_center_channel_only {
        for output_channel in 0..in_output_channels {
            out_channel_map.push(if output_channel == 2 { 1.0 } else { 0.0 });
        }
        return true;
    }
    let upmix_gain = match mono_upmix_method {
        EChannelMapMonoUpmixMethod::Linear => MONO_UP_MIX_LINEAR,
        EChannelMapMonoUpmixMethod::EqualPower => MONO_UP_MIX_EQUAL_POWER,
        EChannelMapMonoUpmixMethod::FullVolume => MONO_UP_MIX_FULL_VOLUME,
    };
    out_channel_map.push(upmix_gain);
    out_channel_map.push(upmix_gain);
    let matrix = output_channel_matrix(in_output_channels as usize);
    if matrix.is_empty() {
        return false;
    }
    for output_channel in 2..in_output_channels {
        if let Some(row) = matrix.get(output_channel as usize) {
            out_channel_map.push(row[ESpeaker::FrontLeft as usize]);
        }
    }
    true
}

/// Append a quad input map using front and side speaker slots.
fn create_2d_quad_input_channel_map(
    in_output_channels: i32,
    out_channel_map: &mut Vec<f32>,
) -> bool {
    let matrix = output_channel_matrix(in_output_channels as usize);
    if matrix.is_empty() {
        return false;
    }
    let input_speakers = [
        ESpeaker::FrontLeft,
        ESpeaker::FrontRight,
        ESpeaker::SideLeft,
        ESpeaker::SideRight,
    ];
    for speaker in input_speakers {
        for output_channel in 0..in_output_channels {
            if let Some(row) = matrix.get(output_channel as usize) {
                out_channel_map.push(row[speaker as usize]);
            }
        }
    }
    true
}

/// Transpose an output-major matrix into input-major order.
fn transpose_output_major_order_to_input_major_order(
    in_input_channels: i32,
    in_output_channels: i32,
    out_channel_map: &mut [f32],
) {
    let copy_of_map = out_channel_map.to_vec();
    let input_count = in_input_channels as usize;
    let output_count = in_output_channels as usize;
    for input_channel in 0..in_input_channels as usize {
        let start = input_channel * output_count;
        for (offset, original_index) in (start..start + output_count).enumerate() {
            let new_index = input_channel + offset * input_count;
            if let (Some(value), Some(slot)) = (
                copy_of_map.get(original_index).copied(),
                out_channel_map.get_mut(new_index),
            ) {
                *slot = value;
            }
        }
    }
}

/// Append a 2D channel map using the supplied input and output layout.
pub fn create_2d_channel_map(
    in_params: &FChannelMapParams,
    out_channel_map: &mut Vec<f32>,
) -> bool {
    if !ensure_valid_channel_counts(in_params.num_input_channels, in_params.num_output_channels) {
        return false;
    }
    let success = if in_params.num_input_channels == 1 {
        create_2d_mono_input_channel_map(
            in_params.num_output_channels,
            in_params.mono_upmix_method,
            in_params.b_is_center_channel_only,
            out_channel_map,
        )
    } else if in_params.num_input_channels == 4 {
        create_2d_quad_input_channel_map(in_params.num_output_channels, out_channel_map)
    } else {
        create_2d_generic_input_channel_map(
            in_params.num_input_channels,
            in_params.num_output_channels,
            out_channel_map,
        )
    };
    if success
        && in_params.order == EChannelMapOrder::InputMajorOrder
        && out_channel_map.len()
            >= (in_params.num_input_channels * in_params.num_output_channels) as usize
    {
        transpose_output_major_order_to_input_major_order(
            in_params.num_input_channels,
            in_params.num_output_channels,
            out_channel_map,
        );
    }
    success
}

/// Append a 5.1 Vorbis channel map in the requested coefficient order.
pub fn create_vorbis_2d_channel_map(
    in_num_output_channels: i32,
    in_order: EChannelMapOrder,
    out_vorbis_channel_map: &mut Vec<f32>,
) -> bool {
    if in_num_output_channels <= 0 || in_num_output_channels > CHANNEL_MAP_MAX_NUM_CHANNELS as i32 {
        return false;
    }
    let matrix = vorbis_channel_matrix(in_num_output_channels as usize);
    if matrix.is_empty() {
        return false;
    }
    for speaker in VORBIS_INPUT_SPEAKERS {
        for output_channel in 0..in_num_output_channels {
            if let Some(row) = matrix.get(output_channel as usize) {
                out_vorbis_channel_map.push(row[speaker as usize]);
            }
        }
    }
    if in_order == EChannelMapOrder::InputMajorOrder
        && out_vorbis_channel_map.len()
            >= (CHANNEL_MAP_VORBIS_NUM_CHANNELS * in_num_output_channels as usize)
    {
        transpose_output_major_order_to_input_major_order(
            CHANNEL_MAP_VORBIS_NUM_CHANNELS as i32,
            in_num_output_channels,
            out_vorbis_channel_map,
        );
    }
    true
}
