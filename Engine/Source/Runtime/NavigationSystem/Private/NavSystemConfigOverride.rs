/// Override behavior policy matching UE 6 ENavSystemOverridePolicy.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ENavSystemOverridePolicy {
    #[default]
    Override = 0,
    Append = 1,
    Skip = 2,
}

/// Level actor overriding world navigation system configuration matching UE 6 ANavSystemConfigOverride.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ANavSystemConfigOverride {
    pub override_policy: ENavSystemOverridePolicy,
    pub load_on_client: bool,
    pub navigation_system_class_name: String,
    pub auto_spawn_missing_nav_data: bool,
}

impl ANavSystemConfigOverride {
    /// Return true when this override should replace or append to the existing navigation system config.
    pub fn should_apply(&self) -> bool {
        self.override_policy != ENavSystemOverridePolicy::Skip
    }
}
