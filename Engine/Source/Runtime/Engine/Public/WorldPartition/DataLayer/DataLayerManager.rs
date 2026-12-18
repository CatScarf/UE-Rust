use crate::data_layer_asset::EDataLayerType;
use crate::data_layer_instance::{EDataLayerRuntimeState, UDataLayerInstance};
use crate::world_data_layers::AWorldDataLayers;

/// Runtime manager controlling DataLayer state transitions and actor visibility filtering.
#[derive(Clone, Debug, Default)]
pub struct UDataLayerManager {
    pub world_data_layers: AWorldDataLayers,
}

impl UDataLayerManager {
    /// Wrap a parsed WorldDataLayers actor container into a queryable manager.
    pub fn from_world_data_layers(world_data_layers: AWorldDataLayers) -> Self {
        Self { world_data_layers }
    }

    /// Return all registered DataLayer instances in deterministic order.
    pub fn get_data_layer_instances(&self) -> &[UDataLayerInstance] {
        &self.world_data_layers.instances
    }

    /// Locate a DataLayer instance matching the given UDataLayerAsset path.
    pub fn get_data_layer_instance_from_asset(
        &self,
        asset_path: &str,
    ) -> Option<&UDataLayerInstance> {
        self.world_data_layers
            .instances
            .iter()
            .find(|inst| inst.matches_asset(asset_path))
    }

    /// Locate a DataLayer instance by instance object name.
    pub fn get_data_layer_instance_from_name(&self, name: &str) -> Option<&UDataLayerInstance> {
        self.world_data_layers
            .instances
            .iter()
            .find(|inst| inst.object_name.eq_ignore_ascii_case(name))
    }

    /// Change the runtime state of matching runtime DataLayers and refresh effective states.
    pub fn set_data_layer_runtime_state(
        &mut self,
        target: &str,
        state: EDataLayerRuntimeState,
        recursive: bool,
    ) -> Result<bool, String> {
        let Some(pos) = self.world_data_layers.instances.iter().position(|inst| {
            inst.matches_asset(target) || inst.object_name.eq_ignore_ascii_case(target)
        }) else {
            return Ok(false);
        };
        if self.world_data_layers.instances[pos].data_layer_type != EDataLayerType::Runtime {
            return Ok(false);
        }
        let parent_name = self.world_data_layers.instances[pos].object_name.clone();
        self.world_data_layers.instances[pos].runtime_state = state;
        if recursive {
            let children: Vec<String> = self
                .world_data_layers
                .instances
                .iter()
                .filter(|c| c.parent_name.as_deref() == Some(parent_name.as_str()))
                .filter(|c| c.is_runtime())
                .map(|c| c.object_name.clone())
                .collect();
            for child in children {
                let _ = self.set_data_layer_runtime_state(&child, state, true)?;
            }
        }
        self.world_data_layers.resolve_effective_states();
        Ok(true)
    }

    /// Read the effective runtime state of a DataLayer asset or instance name.
    pub fn get_effective_runtime_state(&self, target: &str) -> EDataLayerRuntimeState {
        self.get_data_layer_instance_from_asset(target)
            .or_else(|| self.get_data_layer_instance_from_name(target))
            .map_or(EDataLayerRuntimeState::Unloaded, |inst| {
                inst.effective_runtime_state
            })
    }

    /// Determine whether an actor belonging to the given DataLayer paths should be loaded.
    pub fn is_actor_loaded(&self, actor_layers: &[String]) -> bool {
        let runtime_refs: Vec<_> = actor_layers
            .iter()
            .filter_map(|p| {
                self.get_data_layer_instance_from_asset(p)
                    .or_else(|| self.get_data_layer_instance_from_name(p))
            })
            .filter(|inst| inst.is_runtime())
            .collect();
        if runtime_refs.is_empty() {
            return true;
        }
        runtime_refs
            .iter()
            .any(|inst| inst.effective_runtime_state >= EDataLayerRuntimeState::Loaded)
    }

    /// Determine whether an actor belonging to the given DataLayer paths should be visible.
    pub fn is_actor_visible(&self, actor_layers: &[String]) -> bool {
        let matching: Vec<_> = actor_layers
            .iter()
            .filter_map(|p| {
                self.get_data_layer_instance_from_asset(p)
                    .or_else(|| self.get_data_layer_instance_from_name(p))
            })
            .collect();
        if matching.is_empty() {
            return true;
        }
        let runtime: Vec<_> = matching
            .iter()
            .copied()
            .filter(|i| i.is_runtime())
            .collect();
        if !runtime.is_empty() {
            return runtime
                .iter()
                .any(|inst| inst.effective_runtime_state == EDataLayerRuntimeState::Activated);
        }
        matching.iter().any(|inst| inst.is_initially_visible)
    }
}
