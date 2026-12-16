use crate::movie_scene_control_rig_parameter_section::{
    FChannelMapInfo, UMovieSceneControlRigParameterSection,
};
use crate::movie_scene_control_rig_parameter_track::UMovieSceneControlRigParameterTrack;
use crate::rig_hierarchy_defines::ERigControlType;

/// Static helper queries bridging ControlRig controls and MovieScene parameter channels matching UE 6 FControlRigSequencerHelpers.
pub struct FControlRigSequencerHelpers;

impl FControlRigSequencerHelpers {
    /// Return the channel map entry and float channel count for `control_name` on `section`.
    pub fn info_and_num_float_channels<'a>(
        control_type: ERigControlType,
        control_name: &str,
        section: &'a UMovieSceneControlRigParameterSection,
    ) -> (Option<&'a FChannelMapInfo>, usize) {
        let info = section.find_channel_map_info(control_name);
        let count = match control_type {
            ERigControlType::Float | ERigControlType::ScaleFloat => 1,
            ERigControlType::Vector2D => 2,
            ERigControlType::Position | ERigControlType::Rotator | ERigControlType::Scale => 3,
            ERigControlType::TransformNoScale => 6,
            ERigControlType::Transform | ERigControlType::EulerTransform => 9,
            ERigControlType::Bool | ERigControlType::Integer | ERigControlType::Invalid => 0,
        };
        (info, count)
    }

    /// Locate the first track bound to `control_rig_name` across a slice of tracks.
    pub fn find_control_rig_track<'a>(
        tracks: &'a [UMovieSceneControlRigParameterTrack],
        control_rig_name: &str,
    ) -> Option<&'a UMovieSceneControlRigParameterTrack> {
        tracks
            .iter()
            .find(|t| t.control_rig_name.eq_ignore_ascii_case(control_rig_name))
    }
}
