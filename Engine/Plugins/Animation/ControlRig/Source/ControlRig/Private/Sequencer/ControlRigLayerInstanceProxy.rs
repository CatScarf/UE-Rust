use crate::control_rig_hierarchy_mappings::FControlRigIOSettings;
use std::collections::BTreeMap;

/// Linked input pose node pulling from an external AnimInstance proxy matching UE 6 FAnimNode_ControlRigInputPose.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FAnimNodeControlRigInputPose {
    pub linked_instance_name: Option<String>,
}

impl FAnimNodeControlRigInputPose {
    /// Dynamically link this input pose node to `instance_name`.
    pub fn link(&mut self, instance_name: impl Into<String>) {
        self.linked_instance_name = Some(instance_name.into());
    }

    /// Clear any dynamic link to an external anim instance.
    pub fn unlink(&mut self) {
        self.linked_instance_name = None;
    }

    /// Return true when linked to a live source anim instance.
    pub fn is_linked(&self) -> bool {
        self.linked_instance_name.is_some()
    }
}

/// Active ControlRig evaluation track inside FControlRigLayerInstanceProxy.
#[derive(Debug, Default, Clone)]
pub struct FControlRigLayerTrack {
    pub control_rig_id: i32,
    pub rig_name: String,
    pub weight: f32,
    pub input_settings: FControlRigIOSettings,
    pub execute: bool,
}

/// Active Sequencer animation track inside FControlRigLayerInstanceProxy.
#[derive(Debug, Default, Clone)]
pub struct FControlRigLayerAnimTrack {
    pub sequence_id: i32,
    pub sequence_name: String,
    pub from_position: f32,
    pub to_position: f32,
    pub weight: f32,
    pub fire_notifies: bool,
}

/// Proxy managing layered ControlRig and Sequencer animation tracks matching UE 6 FControlRigLayerInstanceProxy.
#[derive(Debug, Default, Clone)]
pub struct FControlRigLayerInstanceProxy {
    pub input_pose: FAnimNodeControlRigInputPose,
    pub control_rig_tracks: BTreeMap<i32, FControlRigLayerTrack>,
    pub anim_tracks: BTreeMap<i32, FControlRigLayerAnimTrack>,
    pub source_anim_instance_name: Option<String>,
    pub last_delta_time: f32,
    pub nodes_constructed: bool,
    pub pose_dirty: bool,
}

impl FControlRigLayerInstanceProxy {
    /// Set the external source anim instance name and link the input pose node.
    pub fn set_source_anim_instance(&mut self, source_name: Option<String>) {
        self.source_anim_instance_name = source_name.clone();
        match source_name {
            Some(name) => self.input_pose.link(name),
            None => self.input_pose.unlink(),
        }
    }

    /// Add or replace a ControlRig track by identifier.
    pub fn add_control_rig_track(&mut self, control_rig_id: i32, rig_name: impl Into<String>) {
        self.control_rig_tracks.insert(
            control_rig_id,
            FControlRigLayerTrack {
                control_rig_id,
                rig_name: rig_name.into(),
                weight: 1.0,
                input_settings: FControlRigIOSettings::default(),
                execute: true,
            },
        );
    }

    /// Update weight, IO settings, and execution state for an existing ControlRig track.
    pub fn update_control_rig_track(
        &mut self,
        control_rig_id: i32,
        weight: f32,
        input_settings: FControlRigIOSettings,
        execute: bool,
    ) {
        if let Some(track) = self.control_rig_tracks.get_mut(&control_rig_id) {
            track.weight = weight;
            track.input_settings = input_settings;
            track.execute = execute;
        }
    }

    /// Remove a ControlRig track by identifier.
    pub fn remove_control_rig_track(&mut self, control_rig_id: i32) {
        self.control_rig_tracks.remove(&control_rig_id);
    }

    /// Return true when `control_rig_id` is registered.
    pub fn has_control_rig_track(&self, control_rig_id: i32) -> bool {
        self.control_rig_tracks.contains_key(&control_rig_id)
    }

    /// Remove all registered ControlRig tracks.
    pub fn reset_control_rig_tracks(&mut self) {
        self.control_rig_tracks.clear();
    }

    /// Add or replace a Sequencer animation track by `sequence_id`.
    pub fn add_animation(&mut self, sequence_id: i32, sequence_name: impl Into<String>) {
        self.anim_tracks.insert(
            sequence_id,
            FControlRigLayerAnimTrack {
                sequence_id,
                sequence_name: sequence_name.into(),
                from_position: 0.0,
                to_position: 0.0,
                weight: 1.0,
                fire_notifies: false,
            },
        );
    }

    /// Update time range, weight, and notify behavior for an animation track.
    pub fn update_anim_track(
        &mut self,
        sequence_id: i32,
        from_position: f32,
        to_position: f32,
        weight: f32,
        fire_notifies: bool,
    ) {
        if let Some(track) = self.anim_tracks.get_mut(&sequence_id) {
            track.from_position = from_position;
            track.to_position = to_position;
            track.weight = weight;
            track.fire_notifies = fire_notifies;
        }
    }

    /// Remove a Sequencer animation track by `sequence_id`.
    pub fn remove_animation(&mut self, sequence_id: i32) {
        self.anim_tracks.remove(&sequence_id);
    }

    /// Mark the blend tree nodes constructed.
    pub fn construct_nodes(&mut self) {
        self.nodes_constructed = true;
    }

    /// Reset all track collections and mark nodes unconstructed.
    pub fn reset_nodes(&mut self) {
        self.control_rig_tracks.clear();
        self.anim_tracks.clear();
        self.nodes_constructed = false;
    }

    /// Mark the evaluated pose clean/reset.
    pub fn reset_pose(&mut self) {
        self.pose_dirty = false;
    }

    /// Return the name of the first registered ControlRig track, if any.
    pub fn first_available_control_rig(&self) -> Option<&str> {
        self.control_rig_tracks
            .values()
            .next()
            .map(|t| t.rig_name.as_str())
    }

    /// Record the latest animation step delta time.
    pub fn update_animation_node(&mut self, delta_time: f32) {
        self.last_delta_time = delta_time;
        self.pose_dirty = true;
    }
}
