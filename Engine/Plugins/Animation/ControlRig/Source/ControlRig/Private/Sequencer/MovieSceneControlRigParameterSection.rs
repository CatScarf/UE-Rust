use crate::movie_scene_control_rig_parameter_buffer::EControlRigControlType;
use crate::movie_scene_control_rig_space_channel::FMovieSceneControlRigSpaceChannel;
use crate::rig_hierarchy_defines::{ERigControlType, persistent_name_hash};
use std::collections::BTreeMap;

/// Channel metadata linking a Sequencer channel back to its ControlRig control matching UE 6 FControlRigChannelMetaData.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigChannelMetaData {
    pub control_type: EControlRigControlType,
    pub control_name: String,
    pub index_within_control: i32,
    pub entity_system_id: u32,
}

impl FControlRigChannelMetaData {
    /// Return true when a valid control name is assigned.
    pub fn is_valid(&self) -> bool {
        !self.control_name.is_empty()
    }
}

/// Named enum parameter value matching UE 6 FEnumParameterNameAndValue.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FEnumParameterNameAndValue {
    pub parameter_name: String,
    pub value: u8,
}

/// Named integer parameter value matching UE 6 FIntegerParameterNameAndValue.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FIntegerParameterNameAndValue {
    pub parameter_name: String,
    pub value: i32,
}

/// Simple frame-keyed scalar curve channel used inside ControlRig parameter sections.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FControlRigScalarCurve {
    pub keys: BTreeMap<i32, f32>,
    pub default_value: f32,
}

impl FControlRigScalarCurve {
    /// Evaluate the curve at `frame` via linear interpolation between surrounding keyframes.
    pub fn evaluate(&self, frame: i32) -> f32 {
        if self.keys.is_empty() {
            return self.default_value;
        }
        if let Some(&exact) = self.keys.get(&frame) {
            return exact;
        }
        let prev = self.keys.range(..frame).next_back();
        let next = self.keys.range(frame..).next();
        match (prev, next) {
            (Some((&t0, &v0)), Some((&t1, &v1))) if t1 > t0 => {
                let alpha = (frame - t0) as f32 / (t1 - t0) as f32;
                v0 + (v1 - v0) * alpha
            }
            (Some((_, &v0)), None) => v0,
            (None, Some((_, &v1))) => v1,
            _ => self.default_value,
        }
    }
}

/// Named enum parameter curve matching UE 6 FEnumParameterNameAndCurve.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FEnumParameterNameAndCurve {
    pub parameter_name: String,
    pub keys: BTreeMap<i32, u8>,
    pub default_value: u8,
}

/// Named integer parameter curve matching UE 6 FIntegerParameterNameAndCurve.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FIntegerParameterNameAndCurve {
    pub parameter_name: String,
    pub keys: BTreeMap<i32, i32>,
    pub default_value: i32,
}

/// Named space-switch control channel matching UE 6 FSpaceControlNameAndChannel.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FSpaceControlNameAndChannel {
    pub control_name: String,
    pub space_curve: FMovieSceneControlRigSpaceChannel,
}

/// Per-control channel layout descriptor matching UE 6 FChannelMapInfo.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FChannelMapInfo {
    pub control_index: i32,
    pub total_channel_index: i32,
    pub channel_index: i32,
    pub parent_control_index: i32,
    pub channel_type_name: String,
    pub mask_index: i32,
    pub category_index: i32,
    pub constraints_index: Vec<u32>,
}

/// Sequencer section storing ControlRig parameter and space channels matching UE 6 UMovieSceneControlRigParameterSection.
#[derive(Debug, Clone)]
pub struct UMovieSceneControlRigParameterSection {
    pub start_frame: i32,
    pub end_frame: i32,
    pub do_not_key: bool,
    pub is_active: bool,
    pub weight: f32,
    pub controls_mask: Vec<bool>,
    pub bool_parameters: BTreeMap<String, BTreeMap<i32, bool>>,
    pub scalar_parameters: BTreeMap<String, FControlRigScalarCurve>,
    pub enum_parameters: Vec<FEnumParameterNameAndCurve>,
    pub integer_parameters: Vec<FIntegerParameterNameAndCurve>,
    pub space_channels: Vec<FSpaceControlNameAndChannel>,
    pub channel_map: BTreeMap<String, FChannelMapInfo>,
    pub last_controls_hash: u32,
}

impl Default for UMovieSceneControlRigParameterSection {
    /// Construct an active section with unit weight and unbounded frame range.
    fn default() -> Self {
        Self {
            start_frame: 0,
            end_frame: i32::MAX,
            do_not_key: false,
            is_active: true,
            weight: 1.0,
            controls_mask: Vec::new(),
            bool_parameters: BTreeMap::new(),
            scalar_parameters: BTreeMap::new(),
            enum_parameters: Vec::new(),
            integer_parameters: Vec::new(),
            space_channels: Vec::new(),
            channel_map: BTreeMap::new(),
            last_controls_hash: 0,
        }
    }
}

impl UMovieSceneControlRigParameterSection {
    /// Register a control entry in `channel_map` and refresh `last_controls_hash`.
    pub fn register_control(&mut self, control_name: &str, control_type: ERigControlType) {
        let control_index = self.channel_map.len() as i32;
        self.channel_map.insert(
            control_name.to_string(),
            FChannelMapInfo {
                control_index,
                total_channel_index: control_index,
                channel_index: control_index,
                parent_control_index: -1,
                channel_type_name: format!("{control_type:?}"),
                mask_index: control_index,
                category_index: 0,
                constraints_index: Vec::new(),
            },
        );
        self.controls_mask.push(true);
        self.recompute_controls_hash();
    }

    /// Look up channel map metadata for `control_name`.
    pub fn find_channel_map_info(&self, control_name: &str) -> Option<&FChannelMapInfo> {
        self.channel_map.get(control_name)
    }

    /// Add or update a scalar parameter keyframe at `frame`.
    pub fn add_scalar_parameter_key(&mut self, name: &str, frame: i32, value: f32) {
        self.scalar_parameters
            .entry(name.to_string())
            .or_default()
            .keys
            .insert(frame, value);
    }

    /// Add or retrieve a space channel for `control_name`.
    pub fn find_or_add_space_channel(
        &mut self,
        control_name: &str,
    ) -> &mut FMovieSceneControlRigSpaceChannel {
        if let Some(pos) = self
            .space_channels
            .iter()
            .position(|c| c.control_name.eq_ignore_ascii_case(control_name))
        {
            return &mut self.space_channels[pos].space_curve;
        }
        self.space_channels.push(FSpaceControlNameAndChannel {
            control_name: control_name.to_string(),
            space_curve: FMovieSceneControlRigSpaceChannel::default(),
        });
        let last = self.space_channels.len() - 1;
        &mut self.space_channels[last].space_curve
    }

    /// Return true when `frame` lies inside `[start_frame, end_frame]`.
    pub fn contains_frame(&self, frame: i32) -> bool {
        frame >= self.start_frame && frame <= self.end_frame
    }

    /// Recompute the deterministic hash of registered control names.
    pub fn recompute_controls_hash(&mut self) {
        let mut h = 0u32;
        for name in self.channel_map.keys() {
            h = h.wrapping_mul(31).wrapping_add(persistent_name_hash(name));
        }
        self.last_controls_hash = h;
    }
}
