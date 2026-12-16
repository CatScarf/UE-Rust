use std::collections::BTreeMap;

use crate::niagara_parameter_binding::{ENiagaraParameterBindingUsage, FNiagaraParameterBinding};

/// Function name for setting a scalar parameter on a bound material parameter collection.
pub const MPC_SET_SCALAR_FUNC_NAME: &str = "SetScalarParameter";

/// Function name for setting a Vector4 parameter on a bound material parameter collection.
pub const MPC_SET_VECTOR4_FUNC_NAME: &str = "SetVector4Parameter";

/// Bound object kind inspected during `ResolveParameterCollection`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FMpcBoundObject {
    Instance(u64),
    CollectionAsset(u64),
}

/// Queued game-thread parameter collection update emitted by CPU VM execution.
#[derive(Clone, Debug, PartialEq)]
pub enum FMpcParameterCommand {
    SetScalar {
        instance_id: u64,
        param_name: String,
        value: f32,
    },
    SetVector4 {
        instance_id: u64,
        param_name: String,
        value: [f32; 4],
    },
}

/// Runtime material parameter collection instance matching `UMaterialParameterCollectionInstance`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FMaterialParameterCollectionInstanceState {
    pub id: u64,
    pub collection_asset_id: u64,
    pub scalar_params: BTreeMap<String, f32>,
    pub vector_params: BTreeMap<String, [f32; 4]>,
}

impl FMaterialParameterCollectionInstanceState {
    /// Construct a world parameter collection instance for the given asset.
    pub fn new(id: u64, collection_asset_id: u64) -> Self {
        Self {
            id,
            collection_asset_id,
            scalar_params: BTreeMap::new(),
            vector_params: BTreeMap::new(),
        }
    }

    /// Set a scalar parameter value matching `SetScalarParameterValue`.
    pub fn set_scalar_parameter_value(&mut self, param_name: impl Into<String>, value: f32) {
        self.scalar_params.insert(param_name.into(), value);
    }

    /// Set a vector parameter value matching `SetVectorParameterValue`.
    pub fn set_vector_parameter_value(&mut self, param_name: impl Into<String>, value: [f32; 4]) {
        self.vector_params.insert(param_name.into(), value);
    }
}

/// Per-instance game-thread state matching `NDIMPCPrivate::FInstanceData_GT`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FNiagaraMpcInstanceData {
    pub bound_parameter_name: String,
    pub resolved_mpc_instance_id: Option<u64>,
    pub pending_commands: Vec<FMpcParameterCommand>,
}

impl FNiagaraMpcInstanceData {
    /// Resolve either a direct MPC instance or a collection asset via the world lookup.
    pub fn resolve_parameter_collection(
        &mut self,
        default_collection_asset: Option<u64>,
        instance_object_params: &BTreeMap<String, FMpcBoundObject>,
        world_collection_to_instance: &BTreeMap<u64, u64>,
    ) {
        let mut bound_collection = default_collection_asset;
        if !self.bound_parameter_name.is_empty()
            && let Some(bound_obj) = instance_object_params.get(&self.bound_parameter_name)
        {
            match *bound_obj {
                FMpcBoundObject::Instance(inst_id) => {
                    self.resolved_mpc_instance_id = Some(inst_id);
                    return;
                }
                FMpcBoundObject::CollectionAsset(asset_id) => {
                    bound_collection = Some(asset_id);
                }
            }
        }
        if let Some(asset_id) = bound_collection {
            self.resolved_mpc_instance_id = world_collection_to_instance.get(&asset_id).copied();
        }
    }

    /// Queue a scalar parameter write matching `NDIMPCPrivate::VMSetScalarParameter`.
    pub fn vm_set_scalar_parameter(&mut self, param_name: impl Into<String>, value: f32) {
        if let Some(instance_id) = self.resolved_mpc_instance_id {
            self.pending_commands.push(FMpcParameterCommand::SetScalar {
                instance_id,
                param_name: param_name.into(),
                value,
            });
        }
    }

    /// Queue a vector4 parameter write matching `NDIMPCPrivate::VMSetVector4Parameter`.
    pub fn vm_set_vector4_parameter(&mut self, param_name: impl Into<String>, value: [f32; 4]) {
        if let Some(instance_id) = self.resolved_mpc_instance_id {
            self.pending_commands
                .push(FMpcParameterCommand::SetVector4 {
                    instance_id,
                    param_name: param_name.into(),
                    value,
                });
        }
    }

    /// Apply all queued game-thread parameter commands onto live MPC instances.
    pub fn flush_commands_to_world(
        &mut self,
        instances: &mut BTreeMap<u64, FMaterialParameterCollectionInstanceState>,
    ) -> usize {
        let mut applied = 0usize;
        for cmd in self.pending_commands.drain(..) {
            match cmd {
                FMpcParameterCommand::SetScalar {
                    instance_id,
                    param_name,
                    value,
                } => {
                    if let Some(mpc) = instances.get_mut(&instance_id) {
                        mpc.set_scalar_parameter_value(param_name, value);
                        applied += 1;
                    }
                }
                FMpcParameterCommand::SetVector4 {
                    instance_id,
                    param_name,
                    value,
                } => {
                    if let Some(mpc) = instances.get_mut(&instance_id) {
                        mpc.set_vector_parameter_value(param_name, value);
                        applied += 1;
                    }
                }
            }
        }
        applied
    }
}

/// Niagara data interface driving `UMaterialParameterCollection` values from CPU scripts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UNiagaraDataInterfaceMaterialParameterCollection {
    pub default_collection: Option<u64>,
    pub collection_binding: FNiagaraParameterBinding,
}

impl UNiagaraDataInterfaceMaterialParameterCollection {
    /// Construct an MPC data interface with UE default user binding constraints.
    pub fn new(default_collection: Option<u64>) -> Self {
        let binding = FNiagaraParameterBinding {
            binding_usage: ENiagaraParameterBindingUsage::User,
            allowed_objects: vec!["UObject".to_string()],
            ..Default::default()
        };
        Self {
            default_collection,
            collection_binding: binding,
        }
    }

    /// Initialize per-instance data and resolve initial MPC target (`InitPerInstanceData`).
    pub fn init_per_instance_data(
        &self,
        instance_object_params: &BTreeMap<String, FMpcBoundObject>,
        world_collection_to_instance: &BTreeMap<u64, u64>,
    ) -> FNiagaraMpcInstanceData {
        let mut data = FNiagaraMpcInstanceData {
            bound_parameter_name: self.collection_binding.resolved_parameter.name.clone(),
            resolved_mpc_instance_id: None,
            pending_commands: Vec::new(),
        };
        data.resolve_parameter_collection(
            self.default_collection,
            instance_object_params,
            world_collection_to_instance,
        );
        data
    }

    /// Refresh resolved parameter collection on tick matching `PerInstanceTick`.
    pub fn per_instance_tick(
        &self,
        instance_data: &mut FNiagaraMpcInstanceData,
        instance_object_params: &BTreeMap<String, FMpcBoundObject>,
        world_collection_to_instance: &BTreeMap<u64, u64>,
    ) -> bool {
        instance_data.resolve_parameter_collection(
            self.default_collection,
            instance_object_params,
            world_collection_to_instance,
        );
        false
    }

    /// Return true only for CPU simulation target matching `CanExecuteOnTarget`.
    pub fn can_execute_on_target(&self, is_gpu_sim: bool) -> bool {
        !is_gpu_sim
    }

    /// Copy settings into destination matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) -> bool {
        destination.default_collection = self.default_collection;
        destination.collection_binding = self.collection_binding.clone();
        true
    }

    /// Return supported CPU function names matching `GetFunctions`.
    pub fn function_names(&self) -> [&'static str; 2] {
        [MPC_SET_SCALAR_FUNC_NAME, MPC_SET_VECTOR4_FUNC_NAME]
    }
}
