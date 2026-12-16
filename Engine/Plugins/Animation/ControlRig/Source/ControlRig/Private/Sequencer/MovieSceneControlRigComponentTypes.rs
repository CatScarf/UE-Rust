use crate::movie_scene_control_rig_space_channel::FMovieSceneControlRigSpaceBaseKey;

/// Entity kind encoded in the top 8 bits of ControlRig MovieScene entity IDs matching UE 6 EControlRigEntityType.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigEntityType {
    #[default]
    Base = 0,
    Space = 1,
    BoolParameter = 2,
    EnumParameter = 3,
    IntegerParameter = 4,
    ScalarParameter = 5,
    VectorParameter = 6,
    TransformParameter = 7,
}

impl EControlRigEntityType {
    /// Convert a raw 8-bit discriminant into EControlRigEntityType.
    pub fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Base,
            1 => Self::Space,
            2 => Self::BoolParameter,
            3 => Self::EnumParameter,
            4 => Self::IntegerParameter,
            5 => Self::ScalarParameter,
            6 => Self::VectorParameter,
            _ => Self::TransformParameter,
        }
    }
}

/// Encode `(index, entity_type)` into a 32-bit MovieScene ControlRig entity ID matching UE 6 EncodeControlRigEntityID.
pub fn encode_control_rig_entity_id(index: u32, entity_type: EControlRigEntityType) -> u32 {
    (index & 0x00FF_FFFF) | (u32::from(entity_type as u8) << 24)
}

/// Decode a 32-bit MovieScene ControlRig entity ID into `(index, entity_type)` matching UE 6 DecodeControlRigEntityID.
pub fn decode_control_rig_entity_id(entity_id: u32) -> (u32, EControlRigEntityType) {
    let index = entity_id & 0x00FF_FFFF;
    let entity_type = EControlRigEntityType::from_u8((entity_id >> 24) as u8);
    (index, entity_type)
}

/// Per-entity import provenance component matching UE 6 FControlRigSourceData.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigSourceData {
    pub track_name: String,
    pub section_index: Option<usize>,
    pub imported_controls_hash: u32,
    pub imported_entity_id: u32,
}

/// Base evaluation component for a ControlRig MovieScene entity matching UE 6 FBaseControlRigEvalData.
#[derive(Debug, Clone, PartialEq)]
pub struct FBaseControlRigEvalData {
    pub section_index: Option<usize>,
    pub control_rig_name: String,
    pub warped_frame: i32,
    pub warped_subframe: f32,
    pub is_active: bool,
    pub has_weight: bool,
    pub was_do_not_key: bool,
    pub anim_mixer_pose_producer: bool,
}

impl Default for FBaseControlRigEvalData {
    /// Initialize with active base evaluation state.
    fn default() -> Self {
        Self {
            section_index: None,
            control_rig_name: String::new(),
            warped_frame: 0,
            warped_subframe: 0.0,
            is_active: true,
            has_weight: false,
            was_do_not_key: false,
            anim_mixer_pose_producer: false,
        }
    }
}

/// Static component type registry IDs for MovieScene ControlRig evaluation matching UE 6 FControlRigComponentTypes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FControlRigComponentTypes {
    pub control_rig_source_id: u32,
    pub base_control_rig_eval_data_id: u32,
    pub accumulated_control_entry_index_id: u32,
    pub space_channel_id: u32,
    pub space_result_id: u32,
    pub tag_base_control_rig: u32,
    pub tag_control_rig_parameter: u32,
    pub tag_space: u32,
    pub tag_ignored_base_control_rig: u32,
    pub last_space_result: Option<FMovieSceneControlRigSpaceBaseKey>,
}

impl Default for FControlRigComponentTypes {
    /// Assign stable sequential component type identifiers matching the UE 6 singleton layout.
    fn default() -> Self {
        Self {
            control_rig_source_id: 1,
            base_control_rig_eval_data_id: 2,
            accumulated_control_entry_index_id: 3,
            space_channel_id: 4,
            space_result_id: 5,
            tag_base_control_rig: 6,
            tag_control_rig_parameter: 7,
            tag_space: 8,
            tag_ignored_base_control_rig: 9,
            last_space_result: None,
        }
    }
}
