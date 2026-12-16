use crate::compiled_data::FNiagaraVariableBase;

/// Binding source data mode matching `ENiagaraRendererSourceDataMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraBindingSourceDataMode {
    #[default]
    Particles,
    Emitter,
}

/// Namespace & static variable permission flags for `FNiagaraParameterBindingConstraints`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraBindingNamespaceFlags {
    pub allow_particle: bool,
    pub allow_emitter: bool,
    pub allow_system: bool,
    pub allow_user: bool,
    pub allow_output: bool,
    pub allow_stack_context: bool,
    pub allow_transient: bool,
    pub allow_static_variables: bool,
}

/// Type descriptor checked by `FNiagaraParameterBindingConstraints::IsTypeAllowed`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraBindingTypeCheck {
    pub type_name: String,
    pub is_static: bool,
    pub is_data_interface: bool,
    pub class_name: String,
    pub implemented_interfaces: Vec<String>,
}

/// Binding constraint filter matching `FNiagaraParameterBindingConstraints` in `NiagaraParameterBindingInterface.cpp`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FNiagaraParameterBindingInterfaceConstraints {
    pub flags: FNiagaraBindingNamespaceFlags,
    pub allowed_type_definitions: Vec<String>,
    pub allowed_data_interfaces: Vec<String>,
    pub allowed_interfaces: Vec<String>,
    pub allowed_objects: Vec<String>,
}

impl FNiagaraParameterBindingInterfaceConstraints {
    /// Return true if `type_def` satisfies type, DI, interface, or object constraints (`IsTypeAllowed`).
    pub fn is_type_allowed(&self, type_def: &FNiagaraBindingTypeCheck) -> bool {
        if self.allowed_type_definitions.contains(&type_def.type_name) {
            return true;
        }
        if type_def.is_static
            && self.flags.allow_static_variables
            && let Some(base) = type_def.type_name.strip_prefix("Static:")
            && self.allowed_type_definitions.iter().any(|t| t == base)
        {
            return true;
        }
        if !type_def.class_name.is_empty() {
            if type_def.is_data_interface {
                if self.allowed_data_interfaces.contains(&type_def.class_name) {
                    return true;
                }
                if type_def
                    .implemented_interfaces
                    .iter()
                    .any(|i| self.allowed_interfaces.contains(i))
                {
                    return true;
                }
            } else if self.allowed_objects.contains(&type_def.class_name) {
                return true;
            }
        }
        false
    }

    /// Return true if `aliased_parameter` belongs to an allowed Niagara namespace (`IsNamespaceAllowed`).
    pub fn is_namespace_allowed(&self, aliased_parameter: &FNiagaraVariableBase) -> bool {
        let name = &aliased_parameter.name;
        if name.starts_with("Particles.") {
            self.flags.allow_particle
        } else if name.starts_with("Emitter.") {
            self.flags.allow_emitter
        } else if name.starts_with("System.") {
            self.flags.allow_system
        } else if name.starts_with("User.") {
            self.flags.allow_user
        } else if name.starts_with("Output.") {
            self.flags.allow_output
        } else if name.starts_with("StackContext.") {
            self.flags.allow_stack_context
        } else if name.starts_with("Transient.") {
            self.flags.allow_transient
        } else {
            false
        }
    }

    /// Validate both namespace and type constraints matching `IsSupportedParameter`.
    pub fn is_supported_parameter(
        &self,
        aliased_parameter: &FNiagaraVariableBase,
        type_check: &FNiagaraBindingTypeCheck,
    ) -> bool {
        self.is_namespace_allowed(aliased_parameter) && self.is_type_allowed(type_check)
    }
}

/// Owner kind inspected by `UE::Niagara::ParameterBindings::GetBindingSourceMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FBindingOwnerKind {
    Renderer(ENiagaraBindingSourceDataMode),
    SimulationStageParticleIterationState,
    Other,
}

/// Determine binding source data mode for an owner matching `GetBindingSourceMode`.
pub fn get_binding_source_mode(owner: FBindingOwnerKind) -> ENiagaraBindingSourceDataMode {
    match owner {
        FBindingOwnerKind::Renderer(mode) => mode,
        FBindingOwnerKind::SimulationStageParticleIterationState => {
            ENiagaraBindingSourceDataMode::Particles
        }
        FBindingOwnerKind::Other => ENiagaraBindingSourceDataMode::Emitter,
    }
}
