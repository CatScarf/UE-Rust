/// Life span applied when a Niagara actor destroys itself on system finish (`0.0001f`).
pub const NIAGARA_ACTOR_FINISH_LIFESPAN: f32 = 0.0001;

/// Level-placeable actor owning a Niagara component matching UE `ANiagaraActor`.
#[derive(Clone, Debug, PartialEq)]
pub struct ANiagaraActor {
    pub asset_path: Option<String>,
    pub component_active: bool,
    pub components_registered: bool,
    pub finish_delegate_bound: bool,
    pub destroy_on_system_finish: bool,
    pub life_span: f32,
    pub reregister_count: u32,
}

impl Default for ANiagaraActor {
    /// Construct a default `ANiagaraActor`.
    fn default() -> Self {
        Self {
            asset_path: None,
            component_active: false,
            components_registered: false,
            finish_delegate_bound: false,
            destroy_on_system_finish: false,
            life_span: 0.0,
            reregister_count: 0,
        }
    }
}

impl ANiagaraActor {
    /// Bind the `OnSystemFinished` notification delegate matching `PostRegisterAllComponents`.
    pub fn post_register_all_components(&mut self) {
        self.components_registered = true;
        self.finish_delegate_bound = true;
    }

    /// Clear the `OnSystemFinished` notification delegate matching `PostUnregisterAllComponents`.
    pub fn post_unregister_all_components(&mut self) {
        self.components_registered = false;
        self.finish_delegate_bound = false;
    }

    /// Configure whether this actor destroys itself when its Niagara system finishes (`SetDestroyOnSystemFinish`).
    pub fn set_destroy_on_system_finish(&mut self, should_destroy: bool) {
        self.destroy_on_system_finish = should_destroy;
    }

    /// Handle `OnNiagaraSystemFinished` by setting short lifespan when configured.
    pub fn on_niagara_system_finished(&mut self) {
        if self.destroy_on_system_finish {
            self.life_span = NIAGARA_ACTOR_FINISH_LIFESPAN;
        }
    }

    /// Return referenced Niagara system asset paths matching `GetReferencedContentObjects`.
    pub fn get_referenced_content_objects(&self) -> Vec<String> {
        self.asset_path.iter().cloned().collect()
    }

    /// Reactivate and reregister the Niagara component matching `ResetInLevel`.
    pub fn reset_in_level(&mut self) {
        self.component_active = true;
        self.reregister_count += 1;
    }
}
