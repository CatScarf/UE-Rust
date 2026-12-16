use std::collections::BTreeMap;

/// Pivot offset coordinate space for mesh renderer entries matching `ENiagaraMeshPivotOffsetSpace`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ENiagaraArrayMeshPivotOffsetSpace {
    #[default]
    Mesh,
    Simulation,
    World,
    Local,
}

/// Mesh entry base properties stored inside `UNiagaraDataInterfaceArrayMesh`.
#[derive(Clone, Debug, PartialEq)]
pub struct FNiagaraMeshRendererMeshPropertiesBase {
    pub mesh_asset_path: String,
    pub scale: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub pivot_offset: [f32; 3],
    pub pivot_offset_space: ENiagaraArrayMeshPivotOffsetSpace,
}

impl Default for FNiagaraMeshRendererMeshPropertiesBase {
    /// Construct default identity mesh entry properties.
    fn default() -> Self {
        Self {
            mesh_asset_path: String::new(),
            scale: [1.0, 1.0, 1.0],
            rotation_deg: [0.0, 0.0, 0.0],
            pivot_offset: [0.0, 0.0, 0.0],
            pivot_offset_space: ENiagaraArrayMeshPivotOffsetSpace::Mesh,
        }
    }
}

impl FNiagaraMeshRendererMeshPropertiesBase {
    /// Compare two mesh property entries within floating-point tolerance (`IsNearlyEqual`).
    pub fn is_nearly_equal(&self, other: &Self, tolerance: f32) -> bool {
        self.mesh_asset_path == other.mesh_asset_path
            && self.pivot_offset_space == other.pivot_offset_space
            && vec3_nearly_equal(self.scale, other.scale, tolerance)
            && vec3_nearly_equal(self.rotation_deg, other.rotation_deg, tolerance)
            && vec3_nearly_equal(self.pivot_offset, other.pivot_offset, tolerance)
    }

    /// Construct a mesh entry from a static mesh asset path with default transform properties.
    pub fn from_mesh_path(mesh_asset_path: impl Into<String>) -> Self {
        Self {
            mesh_asset_path: mesh_asset_path.into(),
            ..Self::default()
        }
    }
}

/// Helper matching `FNDIArrayImplHelper<FNiagaraMeshRendererMeshPropertiesBase>`.
pub struct FNdiArrayMeshHelper;

impl FNdiArrayMeshHelper {
    /// CPU VM access is disabled matching UE `bSupportsCPU = false`.
    pub const SUPPORTS_CPU: bool = false;
    /// GPU shader access is disabled matching UE `bSupportsGPU = false`.
    pub const SUPPORTS_GPU: bool = false;

    /// Convert a slice of static mesh paths into full property entries (`CopyCpuToCpuMemory`).
    pub fn copy_from_static_meshes(
        mesh_paths: &[String],
    ) -> Vec<FNiagaraMeshRendererMeshPropertiesBase> {
        mesh_paths
            .iter()
            .map(|p| FNiagaraMeshRendererMeshPropertiesBase::from_mesh_path(p.clone()))
            .collect()
    }

    /// Append mesh asset name to a diagnostic string matching `AppendValueToString`.
    pub fn append_value_to_string(
        value: &FNiagaraMeshRendererMeshPropertiesBase,
        out_string: &mut String,
    ) {
        if value.mesh_asset_path.is_empty() {
            out_string.push_str("None");
        } else {
            out_string.push_str(&value.mesh_asset_path);
        }
    }
}

/// Niagara data interface holding an array of static meshes for mesh renderer binding.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UNiagaraDataInterfaceArrayMesh {
    pub mesh_data: Vec<FNiagaraMeshRendererMeshPropertiesBase>,
    pub per_instance_overrides: BTreeMap<u64, Vec<FNiagaraMeshRendererMeshPropertiesBase>>,
    pub watched_mesh_assets: Vec<String>,
    pub render_state_recreate_count: u32,
}

impl UNiagaraDataInterfaceArrayMesh {
    /// Construct an array mesh data interface with initial entries.
    pub fn new(mesh_data: Vec<FNiagaraMeshRendererMeshPropertiesBase>) -> Self {
        let mut di = Self {
            mesh_data,
            per_instance_overrides: BTreeMap::new(),
            watched_mesh_assets: Vec::new(),
            render_state_recreate_count: 0,
        };
        di.add_mesh_changed_delegates();
        di
    }

    /// Register mesh change watchers for non-empty mesh entries (`AddMeshChangedDelegates`).
    pub fn add_mesh_changed_delegates(&mut self) {
        self.watched_mesh_assets.clear();
        for entry in &self.mesh_data {
            if !entry.mesh_asset_path.is_empty() {
                self.watched_mesh_assets.push(entry.mesh_asset_path.clone());
            }
        }
    }

    /// Clear registered mesh change watchers (`RemoveMeshChangedDelegates`).
    pub fn remove_mesh_changed_delegates(&mut self) {
        self.watched_mesh_assets.clear();
    }

    /// Trigger render state recreation when a watched mesh changes (`OnMeshChanged`).
    pub fn on_mesh_changed(&mut self) {
        self.render_state_recreate_count = self.render_state_recreate_count.saturating_add(1);
    }

    /// Recreate render state if the reimported asset matches any mesh entry (`OnAssetReimported`).
    pub fn on_asset_reimported(&mut self, asset_path: &str) -> bool {
        if self
            .mesh_data
            .iter()
            .any(|m| m.mesh_asset_path == asset_path)
        {
            self.on_mesh_changed();
            return true;
        }
        false
    }

    /// Iterate meshes for a system instance (or default array) matching `ForEachMesh`.
    pub fn for_each_mesh<FN, FI>(
        &self,
        system_instance_id: Option<u64>,
        mut num_meshes_cb: FN,
        mut iterate_cb: FI,
    ) where
        FN: FnMut(usize),
        FI: FnMut(&FNiagaraMeshRendererMeshPropertiesBase),
    {
        let entries = system_instance_id
            .and_then(|id| self.per_instance_overrides.get(&id))
            .unwrap_or(&self.mesh_data);
        num_meshes_cb(entries.len());
        for entry in entries {
            iterate_cb(entry);
        }
    }

    /// Replace mesh properties and recreate render state matching `SetNiagaraArrayMesh`.
    pub fn set_niagara_array_mesh(
        &mut self,
        system_instance_id: Option<u64>,
        array_data: Vec<FNiagaraMeshRendererMeshPropertiesBase>,
    ) {
        self.remove_mesh_changed_delegates();
        if let Some(id) = system_instance_id {
            self.per_instance_overrides.insert(id, array_data);
        } else {
            self.mesh_data = array_data;
        }
        self.on_mesh_changed();
        self.add_mesh_changed_delegates();
    }

    /// Replace array from static mesh paths and recreate render state matching `SetNiagaraArrayMeshSM`.
    pub fn set_niagara_array_mesh_sm(
        &mut self,
        system_instance_id: Option<u64>,
        mesh_paths: &[String],
    ) {
        let converted = FNdiArrayMeshHelper::copy_from_static_meshes(mesh_paths);
        self.set_niagara_array_mesh(system_instance_id, converted);
    }
}

/// Compare two 3-component float arrays within tolerance.
fn vec3_nearly_equal(a: [f32; 3], b: [f32; 3], tolerance: f32) -> bool {
    (a[0] - b[0]).abs() <= tolerance
        && (a[1] - b[1]).abs() <= tolerance
        && (a[2] - b[2]).abs() <= tolerance
}
