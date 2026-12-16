use hashbrown::HashMap;

/// Mutating/unsupported Grid2D collection functions removed from the reader (`GetFunctionsInternal`).
pub const GRID2D_READER_REMOVED_FUNCTIONS: [&str; 11] = [
    "ClearCell",
    "CopyPreviousToCurrentForCell",
    "SetGridValue",
    "SetVector4Value",
    "SetVector3Value",
    "SetVector2Value",
    "SetFloatValue",
    "GetPreviousVector4Value",
    "SetVectorValue",
    "SetVector2DValue",
    "SetNumCells",
];

/// Source Grid2D collection descriptor inspected during reader initialization.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FGrid2DCollectionTargetDescriptor {
    pub unique_emitter_name: String,
    pub compile_name: String,
    pub proxy_id: u64,
    pub num_attributes: i32,
    pub instance_num_attributes: Option<i32>,
}

/// Per-instance Grid2D reader binding matching `FGrid2DCollectionRWInstanceData_GameThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FGrid2DReaderInstanceData {
    pub target_proxy_id: Option<u64>,
    pub target_instance_bound: bool,
    pub warned_attribute_mismatch: bool,
}

/// Read-only Grid2D collection reader DI matching UE `UNiagaraDataInterfaceGrid2DCollectionReader`.
#[derive(Clone, Debug)]
pub struct UNiagaraDataInterfaceGrid2DCollectionReader {
    pub emitter_name: String,
    pub di_name: String,
    pub use_indirection: bool,
    pub instances_gt: HashMap<u64, FGrid2DReaderInstanceData>,
    pub instances_rt: HashMap<u64, Option<u64>>,
}

impl Default for UNiagaraDataInterfaceGrid2DCollectionReader {
    /// Construct a Grid2D reader with `use_indirection = true` matching UE constructor.
    fn default() -> Self {
        Self {
            emitter_name: String::new(),
            di_name: String::new(),
            use_indirection: true,
            instances_gt: HashMap::new(),
            instances_rt: HashMap::new(),
        }
    }
}

impl UNiagaraDataInterfaceGrid2DCollectionReader {
    /// Compare two Grid2D readers matching `Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.emitter_name == other.emitter_name && self.di_name == other.di_name
    }

    /// Copy configuration into `destination` matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) -> bool {
        destination.emitter_name = self.emitter_name.clone();
        destination.di_name = self.di_name.clone();
        true
    }

    /// Bind `"Emitter.<DIName>"` on the target emitter matching `InitPerInstanceData` (always returns `true`).
    pub fn init_per_instance_data(
        &mut self,
        system_instance_id: u64,
        available_targets: &[FGrid2DCollectionTargetDescriptor],
    ) -> bool {
        let expected_compile = format!("Emitter.{}", self.di_name);
        let target = available_targets.iter().find(|t| {
            t.unique_emitter_name == self.emitter_name && t.compile_name == expected_compile
        });
        let mut inst = FGrid2DReaderInstanceData::default();
        if let Some(t) = target {
            inst.target_proxy_id = Some(t.proxy_id);
            inst.target_instance_bound = t.instance_num_attributes.is_some();
            if let Some(inst_attrs) = t.instance_num_attributes
                && t.num_attributes > 0
                && t.num_attributes != inst_attrs
            {
                inst.warned_attribute_mismatch = true;
            }
        }
        let proxy_id = inst.target_proxy_id;
        self.instances_gt.insert(system_instance_id, inst);
        self.instances_rt.insert(system_instance_id, proxy_id);
        true
    }

    /// Finish late binding when source Grid2D initialized after the reader (`PerInstanceTickPostSimulate`).
    pub fn per_instance_tick_post_simulate(
        &mut self,
        system_instance_id: u64,
        source_instance_ready: bool,
    ) -> bool {
        if let Some(inst) = self.instances_gt.get_mut(&system_instance_id)
            && !inst.target_instance_bound
            && inst.target_proxy_id.is_some()
            && source_instance_ready
        {
            inst.target_instance_bound = true;
        }
        false
    }

    /// Remove game-thread and render-thread instance state matching `DestroyPerInstanceData`.
    pub fn destroy_per_instance_data(&mut self, system_instance_id: u64) {
        self.instances_gt.remove(&system_instance_id);
        self.instances_rt.remove(&system_instance_id);
    }

    /// Return the unique emitter dependency matching `GetEmitterDependencies`.
    pub fn get_emitter_dependencies<'a>(&self, emitter_names: &'a [&'a str]) -> Vec<&'a str> {
        emitter_names
            .iter()
            .copied()
            .find(|&name| name == self.emitter_name)
            .into_iter()
            .collect()
    }

    /// Strip write/clear/resize/previous-vec4 functions matching `GetFunctionsInternal`.
    pub fn filter_reader_functions(functions: &mut Vec<String>) {
        functions.retain(|name| !GRID2D_READER_REMOVED_FUNCTIONS.contains(&name.as_str()));
    }
}
