use crate::composed_sample_track::FComposedTransformSampleTrack;
use crate::rig_hierarchy::URigHierarchy;
use crate::rig_hierarchy_defines::{ERigMetadataType, FRigComponentKey, FRigElementKey};
use crate::rig_hierarchy_element_defines::ERigTransformType;
use crate::sample_track::FSampleTrack;
use crate::sample_track_base::{ESampleTrackType, FSampleTrackIndex};
use crate::sample_track_container::{FSampleTrackEntry, FSampleTrackHost};
use std::collections::BTreeMap;

/// Serialized ControlRig variable snapshot matching UE 6 FControlRigReplayVariable.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FControlRigReplayVariable {
    pub name: String,
    pub cpp_type: String,
    pub value: String,
}

/// Replay playback mode matching UE 6 EControlRigReplayPlaybackMode.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EControlRigReplayPlaybackMode {
    #[default]
    Live = 0,
    ReplayInputs = 1,
    GroundTruth = 2,
    Max = 3,
}

/// Sample-track-backed recording of ControlRig events, poses, metadata, and variables matching UE 6 FControlRigReplayTracks.
#[derive(Debug, Default, Clone)]
pub struct FControlRigReplayTracks {
    pub host: FSampleTrackHost,
    pub is_input: bool,
    pub sample_track_index: FSampleTrackIndex,
    pub element_key_to_track_name: BTreeMap<FRigElementKey, String>,
    pub component_key_to_track_name: BTreeMap<FRigComponentKey, String>,
}

impl FControlRigReplayTracks {
    pub const RIG_VM_EVENT_NAME: &'static str = "RigVMEvent";
    pub const INTERACTION_TYPE_NAME: &'static str = "InteractionType";
    pub const TOPOLOGY_HASH_NAME: &'static str = "TopologyHash";
    pub const METADATA_VERSION_NAME: &'static str = "MetadataVersion";

    /// Reset all recorded tracks and lookup caches.
    pub fn reset(&mut self) {
        self.host.reset();
        self.element_key_to_track_name.clear();
        self.component_key_to_track_name.clear();
        self.sample_track_index = FSampleTrackIndex::default();
    }

    /// Return true when no time samples have been recorded.
    pub fn is_empty(&self) -> bool {
        self.host.container.num_times() == 0
    }

    /// Map a UE 6 ERigMetadataType to its corresponding ESampleTrackType.
    pub fn track_type_from_metadata_type(meta_type: ERigMetadataType) -> ESampleTrackType {
        match meta_type {
            ERigMetadataType::Bool => ESampleTrackType::Bool,
            ERigMetadataType::Float => ESampleTrackType::Float,
            ERigMetadataType::Int32 => ESampleTrackType::Int32,
            ERigMetadataType::Name => ESampleTrackType::String,
            ERigMetadataType::Vector | ERigMetadataType::Rotator => ESampleTrackType::Vector3f,
            ERigMetadataType::Quat => ESampleTrackType::Quatf,
            ERigMetadataType::Transform => ESampleTrackType::Transformf,
            _ => ESampleTrackType::Unknown,
        }
    }

    /// Append a RigVM event name sample at the latest time index.
    pub fn store_rig_vm_event(&mut self, event_name: &str) {
        let track_idx = match self.host.container.track_index(Self::RIG_VM_EVENT_NAME) {
            Some(idx) => idx,
            None => self
                .host
                .container
                .add_track(FSampleTrackEntry::String(FSampleTrack::new(
                    Self::RIG_VM_EVENT_NAME,
                ))),
        };
        if let Some(FSampleTrackEntry::String(track)) = self.host.container.track_mut(track_idx) {
            track.add_sample(event_name.to_string(), 0.0);
        }
    }

    /// Read back the recorded RigVM event name at `time_index`.
    pub fn rig_vm_event(&self, time_index: i32) -> String {
        let Some(track_idx) = self.host.container.track_index(Self::RIG_VM_EVENT_NAME) else {
            return String::new();
        };
        match self.host.container.track(track_idx) {
            Some(FSampleTrackEntry::String(track)) => {
                let mut idx = FSampleTrackIndex::default();
                track
                    .value_at_time_index(time_index, &mut idx)
                    .unwrap_or_default()
            }
            _ => String::new(),
        }
    }

    /// Record the current local transforms of `hierarchy` into per-element transform tracks.
    pub fn store_pose(&mut self, hierarchy: &mut URigHierarchy) {
        let count = hierarchy.num();
        for i in 0..count {
            let Some(key) = hierarchy.element(i).map(|e| e.base.key.clone()) else {
                continue;
            };
            let track_name = self
                .element_key_to_track_name
                .entry(key.clone())
                .or_insert_with(|| format!("{:?}:{}", key.element_type, key.name))
                .clone();
            let xf = hierarchy.get_transform(i, ERigTransformType::CurrentLocal);
            let track_idx = match self.host.container.track_index(&track_name) {
                Some(idx) => idx,
                None => self
                    .host
                    .container
                    .add_track(FSampleTrackEntry::Transform(Box::new(
                        FComposedTransformSampleTrack::new(&track_name),
                    ))),
            };
            if let Some(FSampleTrackEntry::Transform(track)) =
                self.host.container.track_mut(track_idx)
            {
                track.add_sample(&xf, 1.0e-4);
            }
        }
    }

    /// Restore recorded local transforms at `time_index` back into `hierarchy`.
    pub fn restore_pose(&self, time_index: i32, hierarchy: &mut URigHierarchy) -> bool {
        let count = hierarchy.num();
        let mut restored_any = false;
        for i in 0..count {
            let Some(key) = hierarchy.element(i).map(|e| e.base.key.clone()) else {
                continue;
            };
            let track_name = format!("{:?}:{}", key.element_type, key.name);
            let Some(track_idx) = self.host.container.track_index(&track_name) else {
                continue;
            };
            if let Some(FSampleTrackEntry::Transform(track)) = self.host.container.track(track_idx)
            {
                let mut idx = FSampleTrackIndex::default();
                let xf = track.value_at_time_index(time_index, &mut idx);
                hierarchy.set_transform(i, xf, ERigTransformType::CurrentLocal, true);
                restored_any = true;
            }
        }
        restored_any
    }
}

/// Replay asset recording input/output tracks and tolerance thresholds matching UE 6 UControlRigReplay.
#[derive(Debug, Clone)]
pub struct UControlRigReplay {
    pub description: String,
    pub control_rig_object_path: String,
    pub preview_skeletal_mesh_object_path: String,
    pub input_tracks: FControlRigReplayTracks,
    pub output_tracks: FControlRigReplayTracks,
    pub tolerance: f64,
    pub validate_hierarchy_topology: bool,
    pub validate_pose: bool,
    pub validate_metadata: bool,
    pub validate_variables: bool,
    pub playback_mode: EControlRigReplayPlaybackMode,
    pub is_recording: bool,
    pub is_replaying: bool,
    pub paused: bool,
}

impl Default for UControlRigReplay {
    /// Initialize replay with UE 6's default tolerance (`0.001`) and all validations enabled.
    fn default() -> Self {
        Self {
            description: String::new(),
            control_rig_object_path: String::new(),
            preview_skeletal_mesh_object_path: String::new(),
            input_tracks: FControlRigReplayTracks {
                is_input: true,
                ..FControlRigReplayTracks::default()
            },
            output_tracks: FControlRigReplayTracks {
                is_input: false,
                ..FControlRigReplayTracks::default()
            },
            tolerance: 0.001,
            validate_hierarchy_topology: true,
            validate_pose: true,
            validate_metadata: true,
            validate_variables: true,
            playback_mode: EControlRigReplayPlaybackMode::Live,
            is_recording: false,
            is_replaying: false,
            paused: false,
        }
    }
}

impl UControlRigReplay {
    /// Begin recording into input/output tracks, clearing prior recorded samples.
    pub fn start_recording(&mut self) -> bool {
        if self.is_recording || self.is_replaying {
            return false;
        }
        self.input_tracks.reset();
        self.output_tracks.reset();
        self.is_recording = true;
        true
    }

    /// Stop recording and compact all sample tracks.
    pub fn stop_recording(&mut self) -> bool {
        if !self.is_recording {
            return false;
        }
        self.is_recording = false;
        self.input_tracks.host.compact();
        self.output_tracks.host.compact();
        true
    }

    /// Begin playback in `mode` when recorded tracks are available.
    pub fn start_replay(&mut self, mode: EControlRigReplayPlaybackMode) -> bool {
        if self.is_recording || self.input_tracks.is_empty() {
            return false;
        }
        self.playback_mode = mode;
        self.is_replaying = true;
        self.paused = false;
        true
    }

    /// Stop active replay playback and return to Live mode.
    pub fn stop_replay(&mut self) -> bool {
        if !self.is_replaying {
            return false;
        }
        self.is_replaying = false;
        self.paused = false;
        self.playback_mode = EControlRigReplayPlaybackMode::Live;
        true
    }

    /// Return the `[start, end]` recorded time range in seconds.
    pub fn time_range(&self) -> (f64, f64) {
        let n = self.input_tracks.host.container.num_times();
        if n <= 0 {
            return (0.0, 0.0);
        }
        let start = f64::from(self.input_tracks.host.container.absolute_time(0));
        let end = f64::from(self.input_tracks.host.container.absolute_time(n - 1));
        (start, end)
    }

    /// Return true when both input and output tracks contain recorded frames.
    pub fn is_valid_for_testing(&self) -> bool {
        !self.input_tracks.is_empty() && !self.output_tracks.is_empty()
    }
}
