use hashbrown::HashMap;

use crate::compiled_data::ENiagaraSimTarget;
use crate::niagara_renderer_components::{
    FNiagaraRendererComponents, UNiagaraComponentRendererProperties as RuntimeComponentProps,
};

/// Single Niagara-to-USceneComponent property binding (`FNiagaraComponentPropertyBinding`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraComponentPropertyBinding {
    pub attribute_name: String,
    pub property_name: String,
    pub property_type: String,
    pub metadata_setter_name: String,
    pub setter_parameter_defaults: HashMap<String, String>,
}

/// Runtime component renderer properties matching UE `UNiagaraComponentRendererProperties`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UNiagaraComponentRendererProperties {
    pub component_type: String,
    pub component_count_limit: u32,
    pub enabled_binding: String,
    pub visibility_tag_binding: String,
    pub b_assign_components_on_particle_id: bool,
    pub b_create_component_first_particle_frame: bool,
    pub b_only_activate_newly_acquired_components: bool,
    pub b_inherit_owner_visibility: bool,
    pub renderer_visibility: i32,
    pub property_bindings: Vec<FNiagaraComponentPropertyBinding>,
}

impl Default for UNiagaraComponentRendererProperties {
    /// Construct component renderer properties matching UE constructor defaults.
    fn default() -> Self {
        Self {
            component_type: String::new(),
            component_count_limit: 15,
            enabled_binding: "Particles.ComponentsEnabled".to_string(),
            visibility_tag_binding: "Particles.VisibilityTag".to_string(),
            b_assign_components_on_particle_id: true,
            b_create_component_first_particle_frame: false,
            b_only_activate_newly_acquired_components: false,
            b_inherit_owner_visibility: true,
            renderer_visibility: 0,
            property_bindings: Vec::new(),
        }
    }
}

impl UNiagaraComponentRendererProperties {
    /// Return true only for CPU simulations (`UNiagaraComponentRendererProperties::IsSimTargetSupported`).
    pub fn is_sim_target_supported(&self, sim_target: ENiagaraSimTarget) -> bool {
        sim_target == ENiagaraSimTarget::CPUSim
    }

    /// Return whether a property binding with `property_name` is already registered.
    pub fn has_property_binding(&self, property_name: &str) -> bool {
        self.property_bindings
            .iter()
            .any(|b| b.property_name == property_name)
    }

    /// Return whether Niagara attribute type `source_type` converts cleanly into `target_type`.
    pub fn is_convertible(source_type: &str, target_type: &str) -> bool {
        if source_type == target_type {
            return true;
        }
        matches!(
            (source_type, target_type),
            ("float", "double")
                | ("double", "float")
                | ("int32", "bool")
                | ("bool", "int32")
                | ("FVector3f", "FVector")
                | ("FVector", "FVector3f")
                | ("FNiagaraPosition", "FVector")
                | ("FNiagaraPosition", "FVector3f")
                | ("FVector2f", "FVector2D")
                | ("FVector2D", "FVector2f")
                | ("FVector4f", "FVector4")
                | ("FLinearColor", "FColor")
                | ("FLinearColor", "FVector4f")
                | ("FQuat4f", "FQuat")
                | ("FQuat4f", "FRotator")
                | ("FVector3f", "FRotator")
        )
    }

    /// Return all particle attribute names referenced by this renderer.
    pub fn get_bound_attributes(&self) -> Vec<String> {
        let mut attrs = Vec::with_capacity(self.property_bindings.len() + 2);
        if !self.enabled_binding.is_empty() {
            attrs.push(self.enabled_binding.clone());
        }
        if !self.visibility_tag_binding.is_empty() {
            attrs.push(self.visibility_tag_binding.clone());
        }
        for binding in &self.property_bindings {
            if !binding.attribute_name.is_empty() && !attrs.contains(&binding.attribute_name) {
                attrs.push(binding.attribute_name.clone());
            }
        }
        attrs
    }

    /// Convert into runtime component-renderer properties consumed by `FNiagaraRendererComponents`.
    pub fn to_runtime_properties(&self) -> RuntimeComponentProps {
        RuntimeComponentProps {
            component_type_name: self.component_type.clone(),
            component_count_limit: self.component_count_limit,
            b_assign_components_on_particle_id: self.b_assign_components_on_particle_id,
            b_only_create_components_on_particle_spawn: self
                .b_create_component_first_particle_frame,
            b_only_activate_newly_assigned_components: self
                .b_only_activate_newly_acquired_components,
            renderer_visibility: self.renderer_visibility,
            b_is_enabled: true,
            enabled_binding: self.enabled_binding.clone(),
            visibility_tag_binding: self.visibility_tag_binding.clone(),
            ..RuntimeComponentProps::default()
        }
    }

    /// Instantiate a live `FNiagaraRendererComponents` paired with runtime properties.
    pub fn create_emitter_renderer(&self) -> (FNiagaraRendererComponents, RuntimeComponentProps) {
        (
            FNiagaraRendererComponents::default(),
            self.to_runtime_properties(),
        )
    }
}
