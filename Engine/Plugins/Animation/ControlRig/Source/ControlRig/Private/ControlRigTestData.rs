use crate::control_rig_replay::{
    EControlRigReplayPlaybackMode, FControlRigReplayVariable, UControlRigReplay,
};
use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::rig_hierarchy_pose::FRigPose;
use ue_core::transform::FTransform;

/// Single captured input/output frame snapshot matching UE 6 FControlRigTestDataFrame.
#[derive(Debug, Default, Clone)]
pub struct FControlRigTestDataFrame {
    pub absolute_time: f64,
    pub delta_time: f64,
    pub variables: Vec<FControlRigReplayVariable>,
    pub pose: FRigPose,
    pub metadata_bytes: Vec<u8>,
    pub test_metadata: bool,
}

impl FControlRigTestDataFrame {
    /// Capture the current hierarchy pose and timestamp into this frame.
    pub fn store(&mut self, hierarchy: &mut URigHierarchy, absolute_time: f64, delta_time: f64) {
        self.absolute_time = absolute_time;
        self.delta_time = delta_time;
        self.pose = hierarchy.capture_pose();
    }

    /// Restore this frame's pose back into `hierarchy`.
    pub fn restore(&self, hierarchy: &mut URigHierarchy) -> bool {
        if self.pose.is_empty() {
            return false;
        }
        for elem in &self.pose.elements {
            if let Some(idx) = hierarchy.index_of(&elem.index.key) {
                hierarchy.set_transform(
                    idx,
                    elem.local_transform,
                    ERigTransformType::CurrentLocal,
                    false,
                );
                hierarchy.set_curve_value(idx, elem.curve_value);
            }
        }
        true
    }
}

/// Legacy frame-based ControlRig replay and regression test asset matching UE 6 UControlRigTestData.
#[derive(Debug, Default, Clone)]
pub struct UControlRigTestData {
    pub replay: UControlRigReplay,
    pub initial: FControlRigTestDataFrame,
    pub input_frames: Vec<FControlRigTestDataFrame>,
    pub output_frames: Vec<FControlRigTestDataFrame>,
    pub event_queue: Vec<String>,
    pub last_frame_index: Option<usize>,
    pub is_applying_outputs: bool,
}

impl UControlRigTestData {
    /// Return the `[min, max]` time span across recorded input and output frames.
    pub fn time_range(&self) -> (f64, f64) {
        let frames = if !self.output_frames.is_empty() {
            &self.output_frames
        } else {
            &self.input_frames
        };
        let (Some(first), Some(last)) = (frames.first(), frames.last()) else {
            return (0.0, 0.0);
        };
        (first.absolute_time, last.absolute_time)
    }

    /// Locate the frame index closest to or at `seconds` in input or output frames.
    pub fn frame_index_for_time(&self, seconds: f64, input: bool) -> Option<usize> {
        let frames = if input {
            &self.input_frames
        } else {
            &self.output_frames
        };
        if frames.is_empty() {
            return None;
        }
        let mut best = 0usize;
        for (i, frame) in frames.iter().enumerate() {
            if frame.absolute_time <= seconds {
                best = i;
            } else {
                break;
            }
        }
        Some(best)
    }

    /// Begin recording fresh input/output frames.
    pub fn start_recording(&mut self) -> bool {
        self.input_frames.clear();
        self.output_frames.clear();
        self.last_frame_index = None;
        self.replay.start_recording()
    }

    /// End frame recording.
    pub fn stop_recording(&mut self) -> bool {
        self.replay.stop_recording()
    }

    /// Begin replaying recorded frames in `mode`.
    pub fn start_replay(&mut self, mode: EControlRigReplayPlaybackMode) -> bool {
        if self.input_frames.is_empty() {
            return false;
        }
        self.replay.playback_mode = mode;
        self.replay.is_replaying = true;
        true
    }

    /// Stop active frame replay.
    pub fn stop_replay(&mut self) -> bool {
        self.replay.stop_replay()
    }

    /// Return true when equal non-zero counts of input and output frames are present.
    pub fn is_valid_for_testing(&self) -> bool {
        !self.input_frames.is_empty() && self.input_frames.len() == self.output_frames.len()
    }

    /// Validate `actual_pose` against `expected_pose` within `tolerance`, returning mismatch descriptions.
    pub fn compare_poses(expected: &FRigPose, actual: &FRigPose, tolerance: f64) -> Vec<String> {
        let mut errors = Vec::new();
        for exp in &expected.elements {
            let key = &exp.index.key;
            let Some(act) = actual.index_of(key).and_then(|i| actual.elements.get(i)) else {
                errors.push(format!(
                    "Missing element {:?}:{}",
                    key.element_type, key.name
                ));
                continue;
            };
            if !transforms_within_tolerance(&exp.global_transform, &act.global_transform, tolerance)
            {
                errors.push(format!(
                    "Transform mismatch on {:?}:{}",
                    key.element_type, key.name
                ));
            }
            if (f64::from(exp.curve_value - act.curve_value)).abs() > tolerance {
                errors.push(format!(
                    "Curve mismatch on {:?}:{}: expected {} got {}",
                    key.element_type, key.name, exp.curve_value, act.curve_value
                ));
            }
        }
        errors
    }
}

/// Compare two transforms component-wise within `tolerance`.
fn transforms_within_tolerance(a: &FTransform, b: &FTransform, tolerance: f64) -> bool {
    let dt = ((a.translation[0] - b.translation[0]).powi(2)
        + (a.translation[1] - b.translation[1]).powi(2)
        + (a.translation[2] - b.translation[2]).powi(2))
    .sqrt();
    let ds = ((a.scale[0] - b.scale[0]).powi(2)
        + (a.scale[1] - b.scale[1]).powi(2)
        + (a.scale[2] - b.scale[2]).powi(2))
    .sqrt();
    let dot = (a.rotation.0[0] * b.rotation.0[0]
        + a.rotation.0[1] * b.rotation.0[1]
        + a.rotation.0[2] * b.rotation.0[2]
        + a.rotation.0[3] * b.rotation.0[3])
        .abs();
    dt <= tolerance && ds <= tolerance && (1.0 - dot) <= tolerance
}
