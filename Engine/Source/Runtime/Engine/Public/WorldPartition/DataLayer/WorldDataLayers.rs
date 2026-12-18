use crate::data_layer_asset::{EDataLayerType, UDataLayerAsset};
use crate::data_layer_instance::{EDataLayerRuntimeState, UDataLayerInstance};
use asset_registry::FAssetData;
use core_uobject::{package::FPackage, property::FPropertyTag, resource::FObjectExport};
use ue_core::archive::FArchive;

/// World DataLayers actor container holding per-level DataLayer instances.
#[derive(Clone, Debug, Default)]
pub struct AWorldDataLayers {
    pub instances: Vec<UDataLayerInstance>,
    pub epoch: u32,
}

impl AWorldDataLayers {
    /// Scan a world or external-actor package for AWorldDataLayers and its instances.
    pub fn read_from_package(
        bytes: &[u8],
        package: &FPackage,
        assets: &[FAssetData],
    ) -> Result<Option<Self>, String> {
        let Some(actor) = package
            .exports
            .iter()
            .find(|e| package.object(e.class) == Ok("WorldDataLayers"))
        else {
            return Ok(None);
        };
        let tags = FPropertyTag::read(bytes, package, actor)
            .map_err(|e| format!("WorldDataLayers tags: {e}"))?;
        let mut out = Self::default();
        if let Some(tag) = tags.iter().find(|t| t.name == "DataLayerInstances") {
            let mut ar = FArchive::new(tag.data);
            let _remove = ar.i32("DataLayerInstances.RemoveCount").unwrap_or(0);
            let count = ar.count("DataLayerInstances.Count")?;
            for _ in 0..count {
                let id = ar.i32("DataLayerInstance ref")?;
                if id > 0
                    && let Some(exp) = package.exports.get(id as usize - 1)
                {
                    out.instances
                        .push(Self::read_instance(bytes, package, exp, assets)?);
                }
            }
        }
        if out.instances.is_empty() {
            for exp in &package.exports {
                let cls = package.object(exp.class).unwrap_or("");
                if matches!(cls, "DataLayerInstanceWithAsset" | "DataLayerInstance") {
                    out.instances
                        .push(Self::read_instance(bytes, package, exp, assets)?);
                }
            }
        }
        out.resolve_effective_states();
        Ok(Some(out))
    }

    /// Decode one serialized UDataLayerInstanceWithAsset export and its asset type.
    fn read_instance(
        bytes: &[u8],
        package: &FPackage,
        export: &FObjectExport,
        assets: &[FAssetData],
    ) -> Result<UDataLayerInstance, String> {
        let tags = FPropertyTag::read(bytes, package, export)
            .map_err(|e| format!("DataLayerInstance {}: {e}", export.name))?;
        let mut inst = UDataLayerInstance {
            object_name: export.name.clone(),
            ..UDataLayerInstance::default()
        };
        if let Some(tag) = tags.iter().find(|t| t.name == "DataLayerAsset") {
            let id = FArchive::new(tag.data).i32("DataLayerAsset")?;
            if id < 0
                && let Some(path) = package.imported_package(id)?
            {
                inst.asset_path = Some(path.to_owned());
                if let Some(asset) = Self::load_asset(path, assets)? {
                    inst.data_layer_type = asset.data_layer_type;
                }
            }
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bIsInitiallyVisible") {
            inst.is_initially_visible = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "bIsInitiallyLoadedInEditor") {
            inst.is_initially_loaded_in_editor = tag.flags & 16 != 0;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "InitialRuntimeState") {
            let state = match tag.data {
                [b] => match b {
                    1 => EDataLayerRuntimeState::Loaded,
                    2 => EDataLayerRuntimeState::Activated,
                    _ => EDataLayerRuntimeState::Unloaded,
                },
                _ => EDataLayerRuntimeState::from_name(
                    &package.names.resolve(&mut FArchive::new(tag.data))?,
                ),
            };
            inst.initial_runtime_state = state;
            inst.runtime_state = state;
        }
        if let Some(tag) = tags.iter().find(|t| t.name == "Parent") {
            let parent_id = FArchive::new(tag.data).i32("DataLayer Parent")?;
            if parent_id > 0
                && let Some(pexp) = package.exports.get(parent_id as usize - 1)
            {
                inst.parent_name = Some(pexp.name.clone());
            }
        }
        Ok(inst)
    }

    /// Resolve a referenced UDataLayerAsset from the scanned asset registry.
    fn load_asset(path: &str, assets: &[FAssetData]) -> Result<Option<UDataLayerAsset>, String> {
        let Some(entry) = assets
            .iter()
            .find(|a| a.package_name.eq_ignore_ascii_case(path))
        else {
            return Ok(None);
        };
        let bytes =
            std::fs::read(&entry.path).map_err(|e| format!("Read DataLayerAsset {path}: {e}"))?;
        UDataLayerAsset::read(&bytes, path).map(Some)
    }

    /// Propagate parent states downward so children cannot exceed ancestor runtime state.
    pub fn resolve_effective_states(&mut self) {
        for inst in &mut self.instances {
            inst.effective_runtime_state = if inst.data_layer_type == EDataLayerType::Runtime {
                inst.runtime_state
            } else {
                EDataLayerRuntimeState::Unloaded
            };
        }
        for _ in 0..self.instances.len() {
            let snapshot: Vec<_> = self
                .instances
                .iter()
                .map(|i| (i.object_name.clone(), i.effective_runtime_state))
                .collect();
            for inst in &mut self.instances {
                if let Some(parent) = &inst.parent_name
                    && let Some((_, pstate)) = snapshot.iter().find(|(n, _)| n == parent)
                {
                    inst.effective_runtime_state = inst.effective_runtime_state.min(*pstate);
                }
            }
        }
        self.epoch = self.epoch.wrapping_add(1);
    }
}
