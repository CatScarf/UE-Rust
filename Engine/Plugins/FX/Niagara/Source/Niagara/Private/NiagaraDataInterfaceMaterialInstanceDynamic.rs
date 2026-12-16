use std::collections::BTreeMap;

use crate::niagara_parameter_binding::{ENiagaraParameterBindingUsage, FNiagaraParameterBinding};

/// Function name for setting a scalar parameter on a bound material instance dynamic.
pub const SET_SCALAR_PARAMETER_FUNC_NAME: &str = "SetScalarParameter";

/// Function name for setting a Vector4 parameter on a bound material instance dynamic.
pub const SET_VECTOR4_PARAMETER_FUNC_NAME: &str = "SetVector4Parameter";

/// Parameter name specifier key matching UE `FName("Parameter Name")`.
pub const PARAMETER_NAME_SPECIFIER: &str = "Parameter Name";

/// Queued game-thread parameter update emitted by CPU VM execution.
#[derive(Clone, Debug, PartialEq)]
pub enum FMidParameterCommand {
    SetScalar {
        material_id: u64,
        param_name: String,
        value: f32,
    },
    SetVector4 {
        material_id: u64,
        param_name: String,
        value: [f32; 4],
    },
}

/// Runtime material instance dynamic parameter target matching `UMaterialInstanceDynamic`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FMaterialInstanceDynamicState {
    pub id: u64,
    pub scalar_params: BTreeMap<String, f32>,
    pub vector_params: BTreeMap<String, [f32; 4]>,
}

impl FMaterialInstanceDynamicState {
    /// Construct a material instance dynamic state with the given unique identifier.
    pub fn new(id: u64) -> Self {
        Self {
            id,
            scalar_params: BTreeMap::new(),
            vector_params: BTreeMap::new(),
        }
    }

    /// Set a scalar parameter value by name matching `SetScalarParameterValue`.
    pub fn set_scalar_parameter_value(&mut self, param_name: impl Into<String>, value: f32) {
        self.scalar_params.insert(param_name.into(), value);
    }

    /// Set a vector4 parameter value by name matching `SetVectorParameterValue`.
    pub fn set_vector_parameter_value(&mut self, param_name: impl Into<String>, value: [f32; 4]) {
        self.vector_params.insert(param_name.into(), value);
    }
}

/// Function signature descriptor exposed by `UNiagaraDataInterfaceMaterialInstanceDynamic`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FMidFunctionDescriptor {
    pub name: String,
    pub description: String,
    pub value_type: String,
    pub specifier_name: String,
    pub member_function: bool,
    pub requires_exec_pin: bool,
    pub supports_cpu: bool,
    pub supports_gpu: bool,
}

/// Per-instance game-thread state matching `NDIMIDPrivate::FInstanceData_GT`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraMidInstanceData {
    pub resolved_material_id: Option<u64>,
    pub pending_commands: Vec<FMidParameterCommand>,
}

impl FNiagaraMidInstanceData {
    /// Queue a scalar parameter update matching `NDIMIDPrivate::VMSetScalarParameter`.
    pub fn vm_set_scalar_parameter(&mut self, param_name: impl Into<String>, scalar_value: f32) {
        if let Some(material_id) = self.resolved_material_id {
            self.pending_commands.push(FMidParameterCommand::SetScalar {
                material_id,
                param_name: param_name.into(),
                value: scalar_value,
            });
        }
    }

    /// Queue a vector4 parameter update matching `NDIMIDPrivate::VMSetVector4Parameter`.
    pub fn vm_set_vector4_parameter(
        &mut self,
        param_name: impl Into<String>,
        vector4_value: [f32; 4],
    ) {
        if let Some(material_id) = self.resolved_material_id {
            self.pending_commands
                .push(FMidParameterCommand::SetVector4 {
                    material_id,
                    param_name: param_name.into(),
                    value: vector4_value,
                });
        }
    }

    /// Flush queued game-thread commands into a map of live material instances.
    pub fn flush_commands_to_materials(
        &mut self,
        materials: &mut BTreeMap<u64, FMaterialInstanceDynamicState>,
    ) -> usize {
        let mut applied = 0usize;
        for cmd in self.pending_commands.drain(..) {
            match cmd {
                FMidParameterCommand::SetScalar {
                    material_id,
                    param_name,
                    value,
                } => {
                    if let Some(mid) = materials.get_mut(&material_id) {
                        mid.set_scalar_parameter_value(param_name, value);
                        applied += 1;
                    }
                }
                FMidParameterCommand::SetVector4 {
                    material_id,
                    param_name,
                    value,
                } => {
                    if let Some(mid) = materials.get_mut(&material_id) {
                        mid.set_vector_parameter_value(param_name, value);
                        applied += 1;
                    }
                }
            }
        }
        applied
    }
}

/// Niagara data interface driving `UMaterialInstanceDynamic` parameters from CPU scripts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceMaterialInstanceDynamic {
    pub default_material_inst: Option<u64>,
    pub instanced_material_param_binding: FNiagaraParameterBinding,
}

impl UNiagaraDataInterfaceMaterialInstanceDynamic {
    /// Construct a new data interface with UE default user binding constraints (`InitBindingMembers`).
    pub fn new(default_material_inst: Option<u64>) -> Self {
        let mut di = Self {
            default_material_inst,
            instanced_material_param_binding: FNiagaraParameterBinding::default(),
        };
        di.init_binding_members();
        di
    }

    /// Configure user-binding constraints matching `InitBindingMembers`.
    pub fn init_binding_members(&mut self) {
        self.instanced_material_param_binding.binding_usage = ENiagaraParameterBindingUsage::User;
        self.instanced_material_param_binding.allowed_objects = vec!["UObject".to_string()];
    }

    /// Resolve the active material instance ID matching `GetMaterialInstance`.
    pub fn get_material_instance(
        &self,
        instance_object_params: &BTreeMap<String, Option<u64>>,
    ) -> Option<u64> {
        let mut material = self.default_material_inst;
        let resolved_name = &self
            .instanced_material_param_binding
            .resolved_parameter
            .name;
        if !resolved_name.is_empty()
            && let Some(Some(bound_id)) = instance_object_params.get(resolved_name)
        {
            material = Some(*bound_id);
        }
        material
    }

    /// Initialize per-instance game-thread data matching `InitPerInstanceData`.
    pub fn init_per_instance_data(
        &self,
        instance_object_params: &BTreeMap<String, Option<u64>>,
    ) -> FNiagaraMidInstanceData {
        FNiagaraMidInstanceData {
            resolved_material_id: self.get_material_instance(instance_object_params),
            pending_commands: Vec::new(),
        }
    }

    /// Re-resolve the material instance binding on tick matching `PerInstanceTick`.
    pub fn per_instance_tick(
        &self,
        instance_data: &mut FNiagaraMidInstanceData,
        instance_object_params: &BTreeMap<String, Option<u64>>,
    ) -> bool {
        instance_data.resolved_material_id = self.get_material_instance(instance_object_params);
        false
    }

    /// Return true only for CPU simulation target matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(&self, is_gpu_sim: bool) -> bool {
        !is_gpu_sim
    }

    /// Copy settings into destination matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) -> bool {
        destination.default_material_inst = self.default_material_inst;
        destination.instanced_material_param_binding =
            self.instanced_material_param_binding.clone();
        true
    }

    /// Enumerate CPU-only VM functions matching `GetFunctions`.
    pub fn get_functions(&self) -> Vec<FMidFunctionDescriptor> {
        vec![
            FMidFunctionDescriptor {
                name: SET_SCALAR_PARAMETER_FUNC_NAME.to_string(),
                description: "Sets a scalar parameter to a Material instance dynamic by name."
                    .to_string(),
                value_type: "float".to_string(),
                specifier_name: PARAMETER_NAME_SPECIFIER.to_string(),
                member_function: true,
                requires_exec_pin: true,
                supports_cpu: true,
                supports_gpu: false,
            },
            FMidFunctionDescriptor {
                name: SET_VECTOR4_PARAMETER_FUNC_NAME.to_string(),
                description: "Sets a Vector4 parameter to a Material instance dynamic by name."
                    .to_string(),
                value_type: "FVector4f".to_string(),
                specifier_name: PARAMETER_NAME_SPECIFIER.to_string(),
                member_function: true,
                requires_exec_pin: true,
                supports_cpu: true,
                supports_gpu: false,
            },
        ]
    }
}
