use crate::control_rig_hierarchy_mappings::FControlRigIOSettings;
use crate::control_rig_layer_instance_proxy::FControlRigLayerInstanceProxy;

/// Sequencer-driven animation layer instance hosting ControlRig tracks matching UE 6 UControlRigLayerInstance.
#[derive(Debug, Default, Clone)]
pub struct UControlRigLayerInstance {
    pub proxy: FControlRigLayerInstanceProxy,
    pub saved_pose_name: String,
}

impl UControlRigLayerInstance {
    pub const SEQUENCER_POSE_NAME: &'static str = "SequencerPose";

    /// Construct a fresh layer instance with its default pose name.
    pub fn new() -> Self {
        Self {
            proxy: FControlRigLayerInstanceProxy::default(),
            saved_pose_name: Self::SEQUENCER_POSE_NAME.to_string(),
        }
    }

    /// Add a ControlRig track by numeric identifier and rig name.
    pub fn add_control_rig_track(&mut self, control_rig_id: i32, rig_name: impl Into<String>) {
        self.proxy.add_control_rig_track(control_rig_id, rig_name);
    }

    /// Update weight, IO settings, and execution state for an existing ControlRig track.
    pub fn update_control_rig_track(
        &mut self,
        control_rig_id: i32,
        weight: f32,
        input_settings: FControlRigIOSettings,
        execute: bool,
    ) {
        self.proxy
            .update_control_rig_track(control_rig_id, weight, input_settings, execute);
    }

    /// Remove a ControlRig track by numeric identifier.
    pub fn remove_control_rig_track(&mut self, control_rig_id: i32) {
        self.proxy.remove_control_rig_track(control_rig_id);
    }

    /// Return true when a ControlRig track with `control_rig_id` exists.
    pub fn has_control_rig_track(&self, control_rig_id: i32) -> bool {
        self.proxy.has_control_rig_track(control_rig_id)
    }

    /// Clear all ControlRig tracks from the proxy.
    pub fn reset_control_rig_tracks(&mut self) {
        self.proxy.reset_control_rig_tracks();
    }

    /// Add an animation sequence track by sequence identifier.
    pub fn add_animation(&mut self, sequence_id: i32, sequence_name: impl Into<String>) {
        self.proxy.add_animation(sequence_id, sequence_name);
    }

    /// Update playback position, weight, and notify flags for an animation track.
    pub fn update_anim_track(
        &mut self,
        sequence_id: i32,
        from_position: f32,
        to_position: f32,
        weight: f32,
        fire_notifies: bool,
    ) {
        self.proxy.update_anim_track(
            sequence_id,
            from_position,
            to_position,
            weight,
            fire_notifies,
        );
    }

    /// Remove an animation track by sequence identifier.
    pub fn remove_animation(&mut self, sequence_id: i32) {
        self.proxy.remove_animation(sequence_id);
    }

    /// Construct the proxy blend tree nodes.
    pub fn construct_nodes(&mut self) {
        self.proxy.construct_nodes();
    }

    /// Reset all track nodes on the proxy.
    pub fn reset_nodes(&mut self) {
        self.proxy.reset_nodes();
    }

    /// Reset the evaluated pose buffer on the proxy.
    pub fn reset_pose(&mut self) {
        self.proxy.reset_pose();
    }

    /// Return the name of the first active ControlRig track, if any.
    pub fn first_available_control_rig(&self) -> Option<&str> {
        self.proxy.first_available_control_rig()
    }

    /// Return whether different source anim instances are supported.
    pub fn supports_different_source_anim_instance(&self) -> bool {
        true
    }

    /// Advance animation state by `delta_seconds`.
    pub fn native_update_animation(&mut self, delta_seconds: f32) {
        self.proxy.update_animation_node(delta_seconds);
    }
}
