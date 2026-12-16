use std::sync::Arc;

use crate::niagara_data_manager_static_mesh::{
    FNiagaraSharedDataStaticMesh, UNiagaraDataManagerStaticMesh,
};

/// Registration result returned by `get_or_create_shared_data_static_mesh`.
#[derive(Clone, Debug)]
pub struct FSharedStaticMeshRegistration {
    pub shared_data: Arc<FNiagaraSharedDataStaticMesh>,
    pub registered_referencing_components: Vec<u64>,
}

/// Static mesh shared-data lookup helper matching UE `NiagaraSharedDataUtilities::GetOrCreateSharedData_StaticMesh`.
pub fn get_or_create_shared_data_static_mesh(
    manager: &mut UNiagaraDataManagerStaticMesh,
    static_mesh_component_id: u64,
    primitive_id: u32,
    referencing_components: &[u64],
) -> FSharedStaticMeshRegistration {
    let shared_data =
        manager.get_or_create_shared_mesh_data(static_mesh_component_id, primitive_id);
    let mut registered = Vec::with_capacity(referencing_components.len());
    for &comp_id in referencing_components {
        if !registered.contains(&comp_id) {
            registered.push(comp_id);
        }
    }
    FSharedStaticMeshRegistration {
        shared_data,
        registered_referencing_components: registered,
    }
}
