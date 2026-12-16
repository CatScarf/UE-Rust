/// Base state and editor editability rules matching UE `UNiagaraStatelessModule`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UNiagaraStatelessModule {
    pub module_enabled: bool,
    pub debug_draw_enabled: bool,
    pub is_class_default_object: bool,
    pub can_disable_module: bool,
    pub can_debug_draw: bool,
}

impl Default for UNiagaraStatelessModule {
    /// Construct an enabled stateless module with disable and debug draw flags off by default.
    fn default() -> Self {
        Self {
            module_enabled: true,
            debug_draw_enabled: false,
            is_class_default_object: false,
            can_disable_module: true,
            can_debug_draw: false,
        }
    }
}

impl UNiagaraStatelessModule {
    /// Return true when enabled and not a Class Default Object (`IsModuleEnabled`).
    pub fn is_module_enabled(&self) -> bool {
        self.module_enabled && !self.is_class_default_object
    }

    /// Evaluate UE property editability rules matching `CanEditChange`.
    pub fn can_edit_change(&self, property_name: Option<&str>) -> bool {
        let Some(prop) = property_name else {
            return true;
        };
        if prop == "bModuleEnabled" {
            return self.can_disable_module;
        }
        if self.can_disable_module && !self.is_module_enabled() {
            return false;
        }
        if prop == "bDebugDrawEnabled" {
            return self.can_debug_draw;
        }
        true
    }
}
