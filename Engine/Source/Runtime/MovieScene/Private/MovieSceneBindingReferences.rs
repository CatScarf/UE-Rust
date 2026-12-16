use std::collections::HashMap;

/// Single serialized binding reference entry matching UE 6 FMovieSceneBindingReference.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneBindingReference {
    pub id: u128,
    pub locator_path: String,
    pub custom_binding_type: Option<String>,
}

/// Sorted table of binding references inside a sequence matching UE 6 FMovieSceneBindingReferences.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FMovieSceneBindingReferences {
    pub sorted_references: Vec<FMovieSceneBindingReference>,
    pub resolved_cache: HashMap<u128, Vec<u64>>,
}

impl FMovieSceneBindingReferences {
    /// Add a binding locator reference for `id`.
    pub fn add_binding(&mut self, id: u128, locator_path: impl Into<String>) {
        self.sorted_references.push(FMovieSceneBindingReference {
            id,
            locator_path: locator_path.into(),
            custom_binding_type: None,
        });
    }

    /// Remove all references associated with `id`.
    pub fn remove_binding(&mut self, id: u128) {
        self.sorted_references.retain(|r| r.id != id);
        self.resolved_cache.remove(&id);
    }

    /// Return all locator paths bound to `id`.
    pub fn get_references(&self, id: u128) -> Vec<&FMovieSceneBindingReference> {
        self.sorted_references
            .iter()
            .filter(|r| r.id == id)
            .collect()
    }
}
