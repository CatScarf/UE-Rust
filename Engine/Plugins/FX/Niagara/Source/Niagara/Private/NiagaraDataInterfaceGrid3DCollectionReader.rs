use hashbrown::HashMap;

/// Mutating Grid3D collection functions stripped from the read-only reader (`GetFunctionsInternal`).
pub const GRID3D_READER_REMOVED_FUNCTIONS: [&str; 12] = [
    "ClearCell",
    "CopyPreviousToCurrentForCell",
    "CopyMaskedPreviousToCurrentForCell",
    "SetGridValue",
    "SetFullGridValue",
    "SetVector4Value",
    "SetVector3Value",
    "SetVector2Value",
    "SetFloatValue",
    "SetVectorValue",
    "SetVector2DValue",
    "SetNumCells",
];

/// Reference to a target emitter's Grid3D collection DI discovered during reader init.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FGrid3DCollectionTargetDescriptor {
    pub unique_emitter_name: String,
    pub compile_name: String,
    pub proxy_id: u64,
    pub uses_rgba_texture: bool,
    pub instance_initialized: bool,
}

/// Per-system-instance reader binding state matching `FGrid3DCollectionRWInstanceData_GameThread`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FGrid3DReaderInstanceData {
    pub target_proxy_id: Option<u64>,
    pub target_instance_bound: bool,
    pub target_uses_rgba_texture: Option<bool>,
}

/// Read-only Grid3D collection reader DI matching UE `UNiagaraDataInterfaceGrid3DCollectionReader`.
#[derive(Clone, Debug, Default)]
pub struct UNiagaraDataInterfaceGrid3DCollectionReader {
    pub emitter_name: String,
    pub di_name: String,
    pub num_named_attrib_channels: usize,
    pub reader_expects_rgba_texture: bool,
    pub instances_gt: HashMap<u64, FGrid3DReaderInstanceData>,
    pub instances_rt: HashMap<u64, u64>,
}

impl UNiagaraDataInterfaceGrid3DCollectionReader {
    /// Compare two readers matching `UNiagaraDataInterfaceGrid3DCollectionReader::Equals`.
    pub fn equals(&self, other: &Self) -> bool {
        self.emitter_name == other.emitter_name && self.di_name == other.di_name
    }

    /// Copy configuration into `destination` matching `CopyToInternal`.
    pub fn copy_to(&self, destination: &mut Self) -> bool {
        destination.emitter_name = self.emitter_name.clone();
        destination.di_name = self.di_name.clone();
        true
    }

    /// Resolve `"Emitter.<DIName>"` on the target emitter and verify RGBA layout compatibility (`InitPerInstanceData`).
    pub fn init_per_instance_data(
        &mut self,
        system_instance_id: u64,
        available_targets: &[FGrid3DCollectionTargetDescriptor],
    ) -> Result<(), String> {
        let expected_compile_name = format!("Emitter.{}", self.di_name);
        let emitter_exists = available_targets
            .iter()
            .any(|t| t.unique_emitter_name == self.emitter_name);
        if !emitter_exists {
            return Err(format!("Emitter '{}' does not exist", self.emitter_name));
        }

        let target = available_targets
            .iter()
            .find(|t| {
                t.unique_emitter_name == self.emitter_name
                    && t.compile_name == expected_compile_name
            })
            .ok_or_else(|| {
                format!(
                    "Emitter '{}' has no Grid3D Collection DI named '{}'",
                    self.emitter_name, self.di_name
                )
            })?;

        if self.num_named_attrib_channels > 0
            && target.instance_initialized
            && self.reader_expects_rgba_texture != target.uses_rgba_texture
        {
            return Err(format!(
                "RGBA grid mismatch between reader and Emitter '{}' DI '{}'",
                self.emitter_name, self.di_name
            ));
        }

        self.instances_gt.insert(
            system_instance_id,
            FGrid3DReaderInstanceData {
                target_proxy_id: Some(target.proxy_id),
                target_instance_bound: target.instance_initialized,
                target_uses_rgba_texture: target
                    .instance_initialized
                    .then_some(target.uses_rgba_texture),
            },
        );
        self.instances_rt
            .insert(system_instance_id, target.proxy_id);
        Ok(())
    }

    /// Finish late binding when the source grid initialized after the reader (`PerInstanceTickPostSimulate`).
    pub fn per_instance_tick_post_simulate(
        &mut self,
        system_instance_id: u64,
        source_instance_initialized: bool,
        source_uses_rgba_texture: bool,
    ) -> Result<(), String> {
        let Some(inst) = self.instances_gt.get_mut(&system_instance_id) else {
            return Ok(());
        };
        if inst.target_instance_bound || inst.target_proxy_id.is_none() {
            return Ok(());
        }
        if !source_instance_initialized {
            return Err(format!(
                "Source Grid3D DI '{}' on emitter '{}' is not initialized",
                self.di_name, self.emitter_name
            ));
        }
        inst.target_instance_bound = true;
        inst.target_uses_rgba_texture = Some(source_uses_rgba_texture);
        if self.num_named_attrib_channels > 0
            && self.reader_expects_rgba_texture != source_uses_rgba_texture
        {
            return Err(format!(
                "RGBA grid mismatch in post-simulate for emitter '{}' DI '{}'",
                self.emitter_name, self.di_name
            ));
        }
        Ok(())
    }

    /// Release game-thread and render-thread bindings matching `DestroyPerInstanceData`.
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

    /// Strip write/clear/resize functions from a Grid3D function list matching `GetFunctionsInternal`.
    pub fn filter_reader_functions(functions: &mut Vec<String>) {
        functions.retain(|name| !GRID3D_READER_REMOVED_FUNCTIONS.contains(&name.as_str()));
    }
}
