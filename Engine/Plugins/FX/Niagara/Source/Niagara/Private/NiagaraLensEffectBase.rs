use ue_core::transform::{FQuat, FTransform};

/// Camera-attached Niagara lens effect actor matching UE `ANiagaraLensEffectBase`.
#[derive(Clone, Debug, PartialEq)]
pub struct ANiagaraLensEffectBase {
    pub actor_class_name: String,
    pub desired_relative_transform: FTransform,
    pub base_authored_fov: f32,
    pub allow_multiple_instances: bool,
    pub reset_when_retriggered: bool,
    pub emitters_to_treat_as_same: Vec<String>,
    pub destroy_on_system_finish: bool,
    pub only_owner_see: bool,
    pub auto_activate: bool,
    pub component_active: bool,
    pub activation_reset_count: u32,
    pub owning_camera_manager_id: Option<u64>,
    pub removed_from_camera_manager: bool,
    pub system_is_looping: bool,
}

impl Default for ANiagaraLensEffectBase {
    /// Construct lens effect with UE defaults (`BaseAuthoredFOV = 80.0`, `bOnlyOwnerSee = true`, `bResetWhenRetriggered = true`).
    fn default() -> Self {
        Self {
            actor_class_name: "NiagaraLensEffectBase".to_string(),
            desired_relative_transform: FTransform {
                rotation: FQuat([0.0, 0.0, 0.0, 1.0]),
                translation: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            },
            base_authored_fov: 80.0,
            allow_multiple_instances: false,
            reset_when_retriggered: true,
            emitters_to_treat_as_same: Vec::new(),
            destroy_on_system_finish: true,
            only_owner_see: true,
            auto_activate: false,
            component_active: false,
            activation_reset_count: 0,
            owning_camera_manager_id: None,
            removed_from_camera_manager: false,
            system_is_looping: false,
        }
    }
}

impl ANiagaraLensEffectBase {
    /// Return relative transform matching `GetRelativeTransform`.
    pub fn get_relative_transform(&self) -> &FTransform {
        &self.desired_relative_transform
    }

    /// Return authored FOV in degrees matching `GetBaseFOV`.
    pub fn get_base_fov(&self) -> f32 {
        self.base_authored_fov
    }

    /// Return whether multiple instances are allowed matching `ShouldAllowMultipleInstances`.
    pub fn should_allow_multiple_instances(&self) -> bool {
        self.allow_multiple_instances
    }

    /// Return whether retriggering resets the system (`ResetWhenTriggered`).
    pub fn reset_when_triggered(&self) -> bool {
        self.reset_when_retriggered
    }

    /// Check if `other_emitter_class` matches self or `EmittersToTreatAsSame` (`ShouldTreatEmitterAsSame`).
    pub fn should_treat_emitter_as_same(&self, other_emitter_class: Option<&str>) -> bool {
        let Some(other) = other_emitter_class else {
            return false;
        };
        other == self.actor_class_name || self.emitters_to_treat_as_same.iter().any(|c| c == other)
    }

    /// Disable auto-destroy when pooled matching `NotifyWillBePooled`.
    pub fn notify_will_be_pooled(&mut self) {
        self.destroy_on_system_finish = false;
    }

    /// Update authored base FOV matching `AdjustBaseFOV`.
    pub fn adjust_base_fov(&mut self, new_fov: f32) {
        self.base_authored_fov = new_fov;
    }

    /// Register owning player camera manager matching `RegisterCamera`.
    pub fn register_camera(&mut self, camera_manager_id: Option<u64>) {
        self.owning_camera_manager_id = camera_manager_id;
        self.removed_from_camera_manager = false;
    }

    /// Retrigger lens effect on non-dedicated-server worlds matching `NotifyRetriggered`.
    pub fn notify_retriggered(&mut self, is_dedicated_server: bool) {
        if !is_dedicated_server {
            self.component_active = true;
            if self.reset_when_retriggered {
                self.activation_reset_count += 1;
            }
        }
    }

    /// Activate lens effect on non-dedicated-server worlds matching `ActivateLensEffect`.
    pub fn activate_lens_effect(&mut self, is_dedicated_server: bool) {
        if !is_dedicated_server {
            self.component_active = true;
        }
    }

    /// Deactivate lens effect matching `DeactivateLensEffect`.
    pub fn deactivate_lens_effect(&mut self) {
        self.component_active = false;
    }

    /// Unregister from camera manager on end play matching `EndPlay`.
    pub fn end_play(&mut self) {
        if self.owning_camera_manager_id.is_some() {
            self.removed_from_camera_manager = true;
        }
    }

    /// Return whether assigned Niagara system loops matching `IsLooping`.
    pub fn is_looping(&self) -> bool {
        self.system_is_looping
    }
}
