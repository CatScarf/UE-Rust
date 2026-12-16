use crate::rig_hierarchy_defines::FRigElementKey;
use crate::rig_promise::{self, FRigPromise, FRigPromiseGuid, FRigPromiseKey, FRigSpawnKey};
use crate::rig_promise_store::FRigPromiseStore;
use std::collections::BTreeMap;

/// Constructed hierarchy snapshot used to resolve promises.
#[derive(Debug, Default, Clone)]
pub struct FRigConstructedPromiseView {
    pub rig_module_prefix: String,
    pub elements: Vec<FRigElementKey>,
    pub spawn_keys: BTreeMap<FRigElementKey, FRigSpawnKey>,
    pub metadata: BTreeMap<(FRigElementKey, String), String>,
}

/// Elements covered by a single resolved promise matching UE 6 FRigResolvedPromise.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FRigResolvedPromise {
    pub key: FRigPromiseKey,
    pub tenable: bool,
    pub elements: Vec<FRigElementKey>,
}

impl FRigResolvedPromise {
    /// Return the element at the given index, or None when out of bounds.
    pub fn find_element(&self, index: i32) -> Option<FRigElementKey> {
        if index < 0 {
            return None;
        }
        self.elements.get(index as usize).cloned()
    }
}

/// Resolution map binding promises to concrete constructed elements matching UE 6 FRigPromiseResolution.
#[derive(Debug, Default, Clone)]
pub struct FRigPromiseResolution {
    promise_key_to_resolution: BTreeMap<FRigPromiseKey, FRigResolvedPromise>,
}

impl FRigPromiseResolution {
    /// Resolve all tenable and untenable promises in `store` against a constructed hierarchy view.
    pub fn resolve(view: &FRigConstructedPromiseView, store: &FRigPromiseStore) -> Self {
        let mut spawned_elements: BTreeMap<(FRigSpawnKey, u8), Vec<FRigElementKey>> =
            BTreeMap::new();
        let mut static_by_id: BTreeMap<FRigPromiseGuid, FRigElementKey> = BTreeMap::new();

        for element in &view.elements {
            if !rig_promise::is_promisable_element_type(element.element_type) {
                continue;
            }
            if let Some(spawn_key) = view.spawn_keys.get(element) {
                spawned_elements
                    .entry((spawn_key.clone(), element.element_type as u8))
                    .or_default()
                    .push(element.clone());
            }
            let static_id = rig_promise::find_static_element_promise_id(&view.metadata, element);
            if static_id.is_valid() {
                static_by_id.insert(static_id, element.clone());
            }
        }

        let running_module_name = if view.rig_module_prefix.is_empty() {
            String::new()
        } else {
            view.rig_module_prefix[..view.rig_module_prefix.len() - 1].to_string()
        };

        let mut map = BTreeMap::new();
        let mut resolve_one = |promise: &FRigPromise, tenable: bool| {
            if map.contains_key(&promise.key) {
                return;
            }
            let mut resolved = FRigResolvedPromise {
                key: promise.key.clone(),
                tenable,
                elements: Vec::new(),
            };
            if promise.spawn_sites.is_empty() {
                if let Some(static_key) = static_by_id.get(&promise.key.id) {
                    resolved.elements.push(static_key.clone());
                }
                map.insert(promise.key.clone(), resolved);
                return;
            }
            let spawn_module_name = if promise.key.module_name.is_empty() {
                running_module_name.clone()
            } else {
                promise.key.module_name.clone()
            };
            for site in &promise.spawn_sites {
                let spawn_key = FRigSpawnKey {
                    module_name: spawn_module_name.clone(),
                    call_path: site.call_path.clone(),
                };
                if let Some(keys) = spawned_elements.get(&(spawn_key, promise.element_type as u8)) {
                    resolved.elements.extend(keys.iter().cloned());
                }
            }
            map.insert(promise.key.clone(), resolved);
        };

        for promise in store.tenable_promises() {
            resolve_one(promise, true);
        }
        for promise in store.untenable_promises() {
            resolve_one(promise, false);
        }

        Self {
            promise_key_to_resolution: map,
        }
    }

    /// Return the promise key that covers `element`, if any.
    pub fn find_promise(&self, element: &FRigElementKey) -> Option<&FRigPromiseKey> {
        self.promise_key_to_resolution
            .iter()
            .find(|(_, resolved)| resolved.elements.contains(element))
            .map(|(key, _)| key)
    }

    /// Return the resolution entry for a given promise.
    pub fn find_resolved_promise(&self, promise: &FRigPromise) -> Option<&FRigResolvedPromise> {
        self.promise_key_to_resolution.get(&promise.key)
    }

    /// Return the full promise-key-to-resolution map.
    pub fn promise_key_to_resolution_map(&self) -> &BTreeMap<FRigPromiseKey, FRigResolvedPromise> {
        &self.promise_key_to_resolution
    }
}
